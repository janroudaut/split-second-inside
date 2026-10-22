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
    const fixed = !!node.closest?.(".rb-panel");
    tip.style.position = fixed ? "fixed" : "absolute";
    tip.style.left = x + (fixed ? 0 : scrollX) + "px"; tip.style.top = Math.max(8, below ? a.bottom + 8 : a.top - t.height - 8) + (fixed ? 0 : scrollY) + "px";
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
    const keyOf = (i, p) => `p:${i}:${p.r.to}`;
    const linesOf = (s, p) => ((ctx && ctx[s.t]) || {})[p.r.to]?.slice(0, 3) || [];
    const alsoOf = (s, p) => (data.byPage[p.r.to] ? listFor(p.r.to).filter(x => x.t !== s.t).slice(0, 3) : []);
    const extraOf = (i, s, p) => (open.has(keyOf(i, p)) ? 1 + linesOf(s, p).length + (alsoOf(s, p).length ? 1 : 0) : 0);
    subs.forEach((s, i) => s.pages.forEach(p => { p.ex = extraOf(i, s, p); }));
    const leaves = subs.reduce((t, s) => t + Math.max(1, s.pages.reduce((n, p) => n + 1 + p.ex, 0)), 0);
    const wide = !tall && W >= 820, gap = tall ? 0 : wide ? 44 : Math.max(36, Math.min(150, (W - 2 * PAD - wC - wS - wP - 16) / 2));
    const H = tall ? PAD * 2 + ROW * (1 + subs.length + subs.reduce((t, s) => t + s.pages.reduce((n, p) => n + 1 + p.ex, 0), 0)) : PAD * 2 + ROW * leaves;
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
    const details = [];
    let row = 0;
    const placed = subs.map(s => {
      if (tall) { const sy = PAD + ROW * (++row + 0.5); const ps = s.pages.map(p => { const q = { ...p, y: PAD + ROW * (++row + 0.5) }; row += p.ex; return q; }); return { s, sy, ps }; }
      const r0 = row, ps = s.pages.map(p => { const q = { ...p, y: PAD + ROW * (row + 0.5) }; row += 1 + p.ex; return q; });
      if (!ps.length) row += 1;
      const sy = PAD + ROW * (r0 + (row - r0) / 2); return { s, sy, ps };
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
      sub.g.addEventListener("click", () => (ctx ? Promise.resolve() : loadCtx()).then(() => {
        hideTip(true);
        const keys = s.pages.map(p => keyOf(i, p)), all = keys.every(k => open.has(k));
        for (const k of keys) if (all || !open.has(k)) toggle(k);
      }));
      nodes.append(sub.g);
      ps.forEach(p => {
        branch.append(sv("path", { d: tall ? edge(xS + 14, sy + 14, xP, p.y) : edge(xS + wS, sy, xP, p.y) }));
        let link;
        const unfold = () => (ctx ? Promise.resolve() : loadCtx()).then(() => { hideTip(true); toggle(keyOf(i, p)); });
        const pg = box(xP, p.y, p.t, "p", tall ? tw(p.t, 1) : wP, {}, String(p.r.n), unfold, "rb-count");
        link = sv("a", { href: route(p.r.to), class: "rb-link" }, pg.g);
        details.push({ s, r: p.r, y: p.y });
        link.addEventListener("click", e => { e.preventDefault(); unfold(); });
        if (p.ex) {
          pg.g.classList.add("unfolded");
          const x0 = xP + 14, room = Math.max(120, W - x0 - PAD), chars = Math.floor(room / 6.1);
          let yy = p.y + ROW;
          branch.append(sv("path", { d: `M${xP + 6},${p.y + 14} V${p.y + ROW * p.ex}` }));
          const open1 = sv("a", { href: route(p.r.to), class: "rb-xl" }, sv("text", { x: x0, y: yy + 4 }, "→ read this page"));
          nodes.append(open1); yy += ROW;
          for (const [slug, head, snip] of linesOf(s, p)) {
            const a = sv("a", { href: route(p.r.to) + "?id=" + slug, class: "rb-xl" }, sv("text", { x: x0, y: yy + 4 }, cut(`§ ${head.replace(/^\d+(\.\d+)*\.?\s*/, "")} — ${snip.replace(/^…/, "")}`, chars)));
            a.append(sv("title", {}, `${head}: ${snip}`)); nodes.append(a); yy += ROW;
          }
          const also = alsoOf(s, p);
          if (also.length) {
            let cx = x0;
            nodes.append(sv("text", { x: cx, y: yy + 4, class: "rb-xt" }, "also about:"));
            cx += 76;
            for (const t of also) {
              const w = Math.max(40, t.t.length * 6.6 + 16), g = sv("g", { class: "rb-xc", role: "button", tabindex: 0, transform: `translate(${cx},${yy - 9})` }, sv("rect", { width: w, height: 18, rx: 9 }), sv("text", { x: w / 2, y: 13, "text-anchor": "middle" }, t.t));
              g.style.setProperty("--c", col);
              g.append(sv("title", {}, `Dig into ${t.t} on this page`));
              g.addEventListener("click", () => document.dispatchEvent(new CustomEvent("ss-dig-open", { detail: { r: p.r.to.replace(/\.md$/, ""), id: "", s: t.t } })));
              nodes.append(g); cx += w + 6;
            }
          }
        }
        link.style.setProperty("--c", col);
        link.addEventListener("pointerenter", show); tipOn(link, s, p.r);
        nodes.append(link);
      });
    });
    nodes.append(box(xC, cy, title, "c", wC).g);
    const dx = xP + wP + 26, room = W - dx - PAD;
    if (wide && room >= 200) {
      const chars = Math.floor(room / 5.7);
      loadCtx().then(() => {
        if (!svg.isConnected) return;
        for (const d of details) {
          const c = ((ctx[d.s.t] || {})[d.r.to] || [])[0];
          if (!c) continue;
          const [slug, head, snip] = c, a = sv("a", { href: route(d.r.to) + "?id=" + slug, class: "rb-detail" });
          a.append(sv("text", { x: dx, y: d.y - 3, class: "rb-dh" }, cut(head.replace(/^\d+(\.\d+)*\.?\s*/, ""), chars)), sv("text", { x: dx, y: d.y + 10, class: "rb-ds" }, cut(snip.replace(/^…/, ""), chars + 6)));
          a.append(sv("title", {}, `${head}: ${snip}`));
          nodes.append(a);
        }
      });
    }
    return svg;
  };

  // the original mind map: the page in the middle, its subjects around it, the two pages that discuss each one most beyond
  const radial = (here, list, caption, W) => {
    const H = Math.round(Math.max(340, Math.min(W * 0.5, innerHeight * 0.52))), cx = W / 2, cy = H / 2, n = list.length, small = W < 560;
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

  let vmRef = null;
  const titleOfPage = file => (data && data.pages[file]) || file.replace(/\.md$/, "");
  const hereOf = h1 => (h1 ? (h1.textContent || "").replace(/^\s*\d+[a-z]?\s*[—:-]\s*/, "").split(":")[0].trim() : "this page");

  // the four views of the map for one page, in one box (used at the end of a note and inside the panel)
  const makeHole = (file, here, list, cls = "rabbit") => {
    const box = el("aside", cls), head = el("div", "rb-head");
    const mapBtn = el("button", "rb-tab", "Paths"), radBtn = el("button", "rb-tab", "Overview"), chapBtn = el("button", "rb-tab", "By chapter"), listBtn = el("button", "rb-tab", "List");
    mapBtn.title = "Columns: this page, its subjects, then the pages that discuss each one (fold or unfold the extra pages)"; radBtn.title = "This page in the middle, its subjects around it, the two best pages for each"; chapBtn.title = "The same subjects laid along the chapter numbers: where in the story each one appears"; listBtn.title = "Plain text, one subject per line";
    mapBtn.type = radBtn.type = chapBtn.type = listBtn.type = "button";
    head.append(el("h4", "", "🐰 Down the rabbit hole"), el("span", "rb-lead", "The subjects this page touches, and where each is discussed most."), el("span", "rb-tabs", ""));
    head.lastChild.append(radBtn, mapBtn, chapBtn, listBtn);
    const caption = el("p", "rb-cap", "Hover a subject for its meaning; click a page to read the section here."), body = el("div", "rb-body");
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
    new ResizeObserver(() => { const w = width(); if (Math.abs(w - lastW) < 24 || !box.isConnected) return; lastW = w; radBtn.hidden = w < 600; if (w < 600 && mode === "rad") { mapBtn.click(); return; } if (mode === "map") drawMap(); else if (mode === "rad") drawRad(); else if (mode === "chap") drawChap(); }).observe(body);
    box.append(head, body);
    box.start = () => { radBtn.hidden = width() < 600; (radBtn.hidden ? mapBtn : radBtn).click(); };
    return box;
  };

  // ---- the panel: the map and, when you follow a page, the section itself; each step is kept in the stack
  const slugOf = (text, seen) => {
    let t = text.replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1").split(/`([^`]*)`/).map((c, i) => (i % 2 ? c : c.replace(/[*_~]/g, ""))).join("").replace(/&/g, "&amp;").replace(/'/g, "&#39;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
    let sl = t.toLowerCase().trim().replace(/<[^>\d]+>/g, "").replace(/[ -⁯⸀-⹿\\'!"#$%&()*+,./:;<=>?@[\]^`{|}~]/g, "").replace(/\s/g, "-").replace(/-+/g, "-").replace(/^(\d)/, "_$1");
    const n = seen[sl]; seen[sl] = n === undefined ? 0 : n + 1;
    return n === undefined ? sl : `${sl}-${n + 1}`;
  };
  const sectionOf = (md, id) => {
    const lines = md.split("\n"), seen = {};
    let fence = false, from = -1, level = 0;
    for (let i = 0; i < lines.length; i++) {
      if (lines[i].startsWith("```")) fence = !fence;
      const m = !fence && /^(#{1,6})\s+(.*?)(?:\s+:id=(\S+))?\s*$/.exec(lines[i]);
      if (!m) continue;
      if (from >= 0 && m[1].length <= level) return lines.slice(from, i).join("\n");
      if (from < 0 && (m[3] || slugOf(m[2], seen)) === id) { from = i; level = m[1].length; }
    }
    return from >= 0 ? lines.slice(from).join("\n") : null;
  };
  const mdCache = new Map();
  const getMd = file => mdCache.get(file) || (mdCache.set(file, fetch(file.replace(/^\/+/, "")).then(r => (r.ok ? r.text() : "")).catch(() => "")), mdCache.get(file));

  let panel = null, stack = [], saved = null, pendingTab = "", pendingScroll = 0;
  // closing with the button, the cross or Esc remembers where you were; the next opening of the same page restores the step, the view and the scroll
  const closePanel = remember => {
    if (remember === true && panel && stack.length) saved = { file: stack[0].file, stack: stack.slice(), tab: panel.querySelector(".rb-tab.on")?.textContent || "", scroll: panel.querySelector(".rb-pbody")?.scrollTop || 0 };
    panel?.remove(); panel = null; stack = []; hideTip(true); document.documentElement.classList.remove("rb-open"); };
  const emitTo = st => document.dispatchEvent(new CustomEvent("ss-dig-to", { detail: { r: st.file.replace(/\.md$/, ""), id: st.kind === "hole" ? "" : st.id || "" } }));
  const emitStep = st => document.dispatchEvent(new CustomEvent("ss-dig-step", { detail: st }));
  const render = () => {
    if (!panel) return;
    const top = stack[stack.length - 1];
    panel.querySelector(".rb-pcrumbs").replaceChildren(...stack.flatMap((e, i) => [...(i ? [el("span", "rb-psep", "›")] : []), (() => { const b = el(i === stack.length - 1 ? "b" : "button", "rb-pstep", e.label); if (i < stack.length - 1) { b.type = "button"; b.onclick = () => { stack = stack.slice(0, i + 1); emitTo(stack[i]); render(); }; } return b; })()]));
    panel.querySelector(".rb-pback").hidden = stack.length < 2;
    const mapBox = panel.querySelector(".rb-pmap"), body = panel.querySelector(".rb-pbody"), foot = panel.querySelector(".rb-pfoot");
    mapBox.replaceChildren(); body.replaceChildren(); foot.replaceChildren();
    body.scrollTop = 0;
    const file = top.file, hole = top.kind === "hole";
    const list = hole ? top.list : listFor(file);
    mapBox.classList.toggle("alone", hole);
    if (list.length) {
      const h = makeHole(file, hole ? top.here : titleOfPage(file), list, "rb-phole");
      mapBox.append(h); h.start();
      if (pendingTab) { [...h.querySelectorAll(".rb-tab")].find(b => b.textContent === pendingTab && !b.hidden)?.click(); pendingTab = ""; }
      if (top.subject) setTimeout(() => { [...h.querySelectorAll(".rb-s")].find(g => g.textContent.replace(/[+−\d]+$/, "").trim() === top.subject)?.dispatchEvent(new Event("pointerenter")); hideTip(true); }, 150);
    }
    const cites = (data.cited || {})[file] || [];
    if (cites.length) {
      const row = el("div", "rb-cited"); row.append(el("span", "rb-cited-l", "Cited by"));
      for (const [from, n] of cites) { const l = el("a", "", data.pages[from] || from); l.href = route(from); l.title = `${n} link${n > 1 ? "s" : ""}`; row.append(l); }
      foot.append(row);
    }
    if (hole) { pendingScroll = 0; return; }
    const sec = el("div", "markdown-section rb-psec");
    sec.append(el("p", "rb-pload", "Reading the section…"));
    body.append(sec);
    getMd(file).then(md => {
      if (stack[stack.length - 1] !== top) return;
      const part = md && top.id ? sectionOf(md, top.id) : md;
      if (!part) { sec.replaceChildren(el("p", "", "This section could not be shown here (the page may be split into parts)."), Object.assign(el("a", "", "Open the page"), { href: route(file) })); return; }
      sec.innerHTML = vmRef && vmRef.compiler ? vmRef.compiler.compile(part.slice(0, 14000)) : "";
      sec.querySelectorAll("a[href]").forEach(a => { const h = a.getAttribute("href"); if (h && !/^(https?:|#\/|mailto:)/.test(h) && !h.startsWith("#")) a.setAttribute("target", "_self"); });
      sec.querySelectorAll(".mermaid, .dg").forEach(x => x.remove());
      if (pendingScroll) { body.scrollTop = pendingScroll; pendingScroll = 0; }
    });
    const open = el("a", "rb-popen", "Open the page ↗"); open.href = route(file) + (top.id ? "?id=" + top.id : "");
    open.onclick = () => { try { sessionStorage.setItem("ss-hole-next", JSON.stringify({ subject: top.subject || "" })); } catch (e) { /* storage blocked */ } closePanel(); };
    foot.append(open);
  };
  const openPanel = (file, here, list, subject) => {
    const back = !panel && !subject && saved && saved.file === file ? saved : null;
    if (back) saved = null;
    if (!panel) {
      panel = el("aside", "rb-panel"); panel.setAttribute("role", "dialog"); panel.setAttribute("aria-label", "Down the rabbit hole");
      const head = el("div", "rb-phead"), back = el("button", "rb-pback", "←"), x = el("button", "rb-px", "✕");
      back.type = x.type = "button"; back.title = "Back"; x.title = "Close (Esc); the next opening comes back to this step";
      back.onclick = () => { if (stack.length > 1) { stack.pop(); emitTo(stack[stack.length - 1]); render(); } }; x.onclick = () => closePanel(true);
      const pv = el("button", "rb-ppv"); pv.type = "button";
      const paint = () => { pv.textContent = pvOff() ? "👁 previews off" : "👁 previews on"; pv.title = "Hover previews on links of the notes"; };
      pv.onclick = () => { try { localStorage.setItem("ss-pv-off", pvOff() ? "" : "1"); } catch (e) { /* storage blocked */ } paint(); }; paint();
      const tr = el("button", "rb-ppv rb-ptree", "🌳 tree"); tr.type = "button"; tr.title = "Every step of this dive, as a tree";
      tr.onclick = () => document.dispatchEvent(new CustomEvent("ss-tree-toggle"));
      head.append(back, el("span", "rb-pcrumbs"), tr, pv, x);
      panel.append(head, el("div", "rb-pmap"), el("div", "rb-pbody"), el("div", "rb-pfoot"));
      document.body.append(panel); document.documentElement.classList.add("rb-open");
    }
    if (back) { stack = back.stack; pendingTab = back.tab; pendingScroll = back.scroll; }
    else if (!stack.length || stack[0].file !== file) stack = [{ kind: "hole", file, here, list, label: "🐰 " + here, subject }];
    else { stack = [stack[0]]; stack[0].subject = subject; }
    render();
  };
  const peek = (to, id, subject) => {
    if (!panel) return false;
    const file = to.replace(/^#\/?/, "").split("?")[0].replace(/\.md$/, "") + ".md";
    const st = { kind: "peek", file, id: id || "", subject: subject || "", label: titleOfPage(file) };
    stack.push(st); render(); emitStep({ r: file.replace(/\.md$/, ""), id: st.id, t: st.label, s: st.subject, peek: true });
    return true;
  };
  // ---- hover previews on any internal link, recursive (a link inside a card previews in turn); the section is rendered as in the panel
  const pvOff = () => { try { return !!localStorage.getItem("ss-pv-off"); } catch (e) { return false; } };
  let cards = [], pvShow = 0, pvHide = 0, pvOver = null;
  const closeCards = from => { while (cards.length > from) cards.pop().remove(); };
  const pvArm = () => { clearTimeout(pvHide); pvHide = setTimeout(() => closeCards(0), 380); };
  const pvTarget = a => {
    const h = a.getAttribute("href") || "";
    if (!h || h.startsWith("javascript:") || a.classList.contains("rb-link") || a.closest(".rb-tip, .rabbit, .rb-chips, .sticky-bar, .rb-pcrumbs, .rb-cited, .rb-pfoot, .rb-phead, .rb-pmap, .hubnav, .pv-f")) return null;
    if (h.startsWith("#/")) { const [to, id] = h.slice(2).split("?id="); return to ? { file: to.replace(/\.md$/, "") + ".md", id: id || "" } : null; }
    let u; try { u = new URL(a.href, location.href); } catch (e) { return null; }
    return /^https?:$/.test(u.protocol) ? { other: u, href: u.href } : null;
  };
  const OTHER = u => {
    const path = decodeURIComponent(u.pathname), hash = u.hash.replace(/^#/, "");
    if (u.origin !== location.origin) return ["External link", `Leaves this site: ${u.host}.`];
    const q = new URLSearchParams(hash);
    if (/\/viewer(-full)?\/$/.test(path)) return ["Data viewer", q.get("ark") ? `Opens the interactive viewer on ${q.get("ark")}${q.get("i") ? `, entry ${q.get("i")}` : ""}.` : q.get("q") ? `Opens the viewer's search for “${q.get("q")}”.` : "The interactive viewer of the game's archives (private reduced copy)."];
    if (/\/play\/$/.test(path)) return ["Play", "The browser build: the first lap of a level over your own game files (WebGPU)."];
    if (/\/native\//.test(path)) return ["Download", `A native build (${path.split(".").pop()}) of the port, for ${/win/.test(path) ? "Windows" : /arm64/.test(path) ? "Raspberry Pi / Linux arm64" : /linux/.test(path) ? "Linux amd64" : "your machine"}.`];
    if (/\/extras\//.test(path)) return ["Interactive page", path.split("/").pop()];
    return ["Link", path];
  };
  const lead = md => md.replace(/```[\s\S]*?```/g, "").replace(/^---[\s\S]*?---\n/, "").split("\n").filter(l => l.trim() && !/^(#|>|\||<|!\[|:::|[-*]\s*\[)/.test(l.trim())).join("\n\n");
  const intro = md => { const i = md.search(/\n##\s/); const head = (i > 0 ? md.slice(0, i) : md).replace(/^---[\s\S]*?---\n/, "").replace(/^>.*$/gm, ""); return head.replace(/^#.*$/gm, "").trim().length > 40 ? head : lead(md); };
  const showCard = async (a, t, level) => {
    const card = el("div", "pv"), body = el("div", "markdown-section pv-b");
    card.dataset.level = level;
    if (t.other) {
      if (pvOver !== a) return;
      const [kind, text] = OTHER(t.other), ext = t.other.origin !== location.origin;
      body.append(el("p", "", text), el("p", "pv-url", cut(t.other.href.replace(/^https?:\/\//, ""), 90)));
      const foot = el("div", "pv-f"), open = el("a", "", "Open ↗"); open.href = t.other.href; if (ext) { open.target = "_blank"; open.rel = "noopener"; }
      foot.append(open);
      card.append(Object.assign(el("div", "pv-h"), { textContent: kind }), body, foot);
      return place(card, a, level);
    }
    const md = await getMd(t.file);
    if (!md || pvOver !== a || !vmRef?.compiler) return;
    const part = (t.id && sectionOf(md, t.id)) || intro(md);
    if (!part) return;
    const heading = /^#{1,6}\s+(.*)$/m.exec(part)?.[1].replace(/\s+:id=\S+$/, "") || "";
    const head = el("div", "pv-h"); head.append(el("b", "", titleOfPage(t.file)), ...(t.id && heading ? [" › ", el("span", "", cut(heading, 70))] : []));
    body.innerHTML = vmRef.compiler.compile(part.replace(/^#{1,6}\s+.*\n/, "").slice(0, 2400));
    body.querySelectorAll(".mermaid, .dg, img, table").forEach(x => x.remove());
    body.querySelectorAll("a[href]").forEach(x => { const h = x.getAttribute("href"); if (h && !/^(https?:|#\/|mailto:)/.test(h) && !h.startsWith("#")) x.setAttribute("target", "_self"); });
    const foot = el("div", "pv-f"), open = el("a", "", "Open ↗"), dig = el("button", "", "🐰 Dig deeper");
    open.href = "#/" + t.file.replace(/\.md$/, "") + (t.id ? "?id=" + t.id : ""); dig.type = "button";
    dig.onclick = () => { closeCards(0); const f = vmRef.route?.file || ""; if (!panel) openPanel(f, hereOf(document.querySelector(".markdown-section h1")), listFor(f), ""); peek("#/" + t.file, t.id, ""); };
    foot.append(open, dig);
    card.append(head, body, foot);
    place(card, a, level);
  };
  const place = (card, a, level) => {
    closeCards(level);
    document.body.append(card); cards.push(card);
    const r = a.getBoundingClientRect(), w = Math.min(460, innerWidth - 16);
    if (innerWidth < 700) { card.classList.add("pv-sheet"); }
    else {
      card.style.width = w + "px";
      card.style.left = Math.max(8, Math.min(r.left, innerWidth - w - 8)) + "px";
      const h = card.offsetHeight, below = innerHeight - r.bottom - 12;
      card.style.top = (h <= below || below >= r.top ? r.bottom + 6 : Math.max(8, r.top - h - 6)) + "px";
    }
    card.addEventListener("pointerenter", () => clearTimeout(pvHide));
    card.addEventListener("pointerleave", pvArm);
  };
  if (matchMedia("(hover: hover)").matches) {
    document.addEventListener("pointerover", e => {
      const a = e.target.closest?.("a[href]");
      if (!a || pvOff()) return;
      const t = pvTarget(a);
      if (!t || (t.file && t.file === vmRef?.route?.file && !t.id)) return;
      pvOver = a; clearTimeout(pvHide); clearTimeout(pvShow);
      const level = a.closest(".pv") ? +a.closest(".pv").dataset.level + 1 : 0;
      pvShow = setTimeout(() => showCard(a, t, level), 350);
    });
    document.addEventListener("pointerout", e => { const a = e.target.closest?.("a[href]"); if (a && a === pvOver) { pvOver = null; clearTimeout(pvShow); pvArm(); } });
  }
  addEventListener("hashchange", () => closeCards(0));
  document.addEventListener("click", e => { clearTimeout(pvShow); if (!e.target.closest?.(".pv")) closeCards(0); }, true);
  // touch: a long press on a link opens the card (a tap still follows the link); a tap elsewhere closes it
  let lp = 0, lpHit = false;
  document.addEventListener("touchstart", e => {
    lpHit = false; clearTimeout(lp);
    if (e.target.closest?.(".pv")) return;
    closeCards(0);
    const a = e.target.closest?.("a[href]"), t = a && !pvOff() && pvTarget(a);
    if (!t || (t.file && t.file === vmRef?.route?.file && !t.id)) return;
    lp = setTimeout(() => { lpHit = true; pvOver = a; showCard(a, t, 0); }, 450);
  }, { passive: true });
  for (const ev of ["touchmove", "touchend", "touchcancel"]) document.addEventListener(ev, () => clearTimeout(lp), { passive: true });
  addEventListener("click", e => { if (lpHit) { lpHit = false; e.preventDefault(); e.stopPropagation(); } }, true);
  document.addEventListener("contextmenu", e => { if (lpHit && e.target.closest?.("a[href]")) e.preventDefault(); });

  // ---- with the panel open, the subjects of the section being read light up on the map and in the chips
  let liveRaf = 0;
  const live = () => {
    liveRaf = 0;
    const file = vmRef?.route?.file;
    if (!file) return;
    if (!ctx) return void loadCtx().then(live);
    const hs = [...document.querySelectorAll(".markdown-section h2[id], .markdown-section h3[id], .markdown-section h4[id]")];
    const cur = hs.filter(h => h.getBoundingClientRect().top < 140).pop();
    const up = cur && hs.slice(0, hs.indexOf(cur)).reverse().find(h => h.tagName === "H2");
    const ids = new Set([cur?.id, up?.id].filter(Boolean));
    const on = new Set(Object.keys(ctx).filter(t => ((ctx[t] || {})[file] || []).some(c => ids.has(c[0]))));
    const bar = document.querySelector(".sticky-bar");
    if (bar && data.byPage[file]) {
      let box = bar.querySelector(".sb-live");
      if (!box) { box = el("span", "sb-live"); (bar.querySelector(".sb-rb") || bar.querySelector(".sb-up"))?.before(box); }
      const names = [...on].filter(t => listFor(file).some(x => x.t === t)).slice(0, 3), key = names.join("|");
      if (box.dataset.k !== key) {
        box.dataset.k = key;
        box.replaceChildren(...names.map(t => { const b = el("button", "sb-subj", t); b.type = "button"; b.title = "Dig into this subject"; b.onclick = () => openPanel(file, hereOf(document.querySelector(".markdown-section h1")), listFor(file), t); return b; }));
      }
    }
    document.querySelectorAll(".rb-s, .rb-chip").forEach(n => n.classList.toggle("rb-live", on.has(n.textContent.replace(/[+−\d]+$/, "").trim())));
  };
  addEventListener("scroll", () => { if (!liveRaf) liveRaf = requestAnimationFrame(live); }, true);
  document.addEventListener("ss-dig-step", () => loadCtx().then(live));
  document.addEventListener("keydown", e => { if (e.key === "Escape" && panel) closePanel(true); });
  document.addEventListener("ss-dig-open", e => { if (e.detail && panel) peek("#/" + e.detail.r, e.detail.id, e.detail.s); });
  // links of the map, of the cards and of the panel open the section in the panel
  addEventListener("click", e => {
    const a = e.target.closest?.(".rabbit a[href^='#/'], .rb-tip a[href^='#/'], .rb-panel a[href^='#/']");
    if (a?.classList.contains("rb-link")) return;
    if (!a || e.defaultPrevented || e.ctrlKey || e.metaKey || e.shiftKey) return;
    if (a.classList.contains("rb-popen")) return;
    const [to, id] = a.getAttribute("href").split("?id=");
    const sub = a.closest(".rb-tip")?.querySelector(".rb-tt")?.textContent.split(" in ")[0] || "";
    if (!panel && a.closest(".rabbit, .rb-tip")) { const f = (vmRef?.route?.file) || ""; panel = null; openPanel(f, hereOf(document.querySelector(".markdown-section h1")), listFor(f), ""); }
    if (peek(to, id, sub)) { e.preventDefault(); e.stopPropagation(); hideTip(true); }
  }, true);

  const decorate = vm => {
    vmRef = vm;
    const sec = document.querySelector(".markdown-section");
    if (!sec || !data) return;
    sec.querySelector(".rabbit")?.remove();
    document.querySelector(".hubnav-rb")?.remove();
    sec.querySelector(".rb-chips")?.remove();
    sec.querySelector(".sb-rb")?.remove();
    closePanel();
    const file = (vm.route && vm.route.file) || "";
    if (saved && saved.file !== file) saved = null;
    const list = listFor(file).length ? listFor(file) : listFor(file.replace(/\/[^/]+\.md$/, ".md"));
    if (!list || !list.length) return;
    const h1 = sec.querySelector("h1"), here = hereOf(h1);
    const box = el("aside", "rabbit rb-stub");
    const rnd = el("button", "rb-random", "🐰 Surprise me"); rnd.type = "button";
    rnd.onclick = () => { const keys = Object.keys(data.byPage); location.hash = "#/" + keys[Math.floor(Math.random() * keys.length)].replace(/\.md$/, ""); };
    sec.append(box);
    const dive = subject => openPanel(file, here, list, subject);
    const go = el("button", "rb-stub-go", "🐰 Down the rabbit hole: " + list.map(x => x.t).join(" · ")); go.type = "button"; go.onclick = () => dive();
    box.append(go, rnd);
    const mk = cls => { const b = el("button", cls, "🐰 Rabbit hole"); b.type = "button"; b.title = "Down the rabbit hole: the subjects of this page and where they lead"; b.onclick = () => (panel ? closePanel(true) : dive()); return b; };
    document.querySelector(".hubnav")?.append(mk("hubnav-rb"));
    const up = sec.querySelector(".sticky-bar .sb-up");
    if (up) up.before(mk("sb-rb"));
    if (h1) {
      const chips = el("div", "rb-chips");
      chips.append(el("span", "rb-chips-l", "🐰 Go down:"));
      for (const s of list) { const c = el("button", "rb-chip", s.t); c.type = "button"; c.title = `${s.n} mentions here · ${s.r.length} pages talk about it`; c.onclick = () => dive(s.t); chips.append(c); }
      (h1.nextElementSibling && /lvl|topics/.test(h1.nextElementSibling.className) ? h1.nextElementSibling : h1).after(chips);
    }
  };
  window.$docsify = window.$docsify || {};
  window.$docsify.plugins = (window.$docsify.plugins || []).concat((hook, vm) => hook.doneEach(() => setTimeout(() => load().then(() => decorate(vm)), 500)));
})();
