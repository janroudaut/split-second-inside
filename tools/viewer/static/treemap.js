"use strict";
/* Size map: squarified treemap and linear offset map of the archives (canvas, layout computed here from /api/map and /api/archives). */
(() => {
  const { h, $, fmtSize, hex } = V;
  const cache = {};
  const GUT = 84, ROW_H = 22;
  let seq = 0, built = "", ui = null, ro = null;

  const dark = () => document.documentElement.dataset.theme ? document.documentElement.dataset.theme === "dark" : matchMedia("(prefers-color-scheme: dark)").matches;
  function kindColor(k) {
    const d = dark(), s = V.kindSat(k);
    return `hsl(${V.kindHue(k)} ${s * (d ? 45 : 55)}% ${d ? 36 : 70}%)`;
  }
  const css = v => getComputedStyle(document.documentElement).getPropertyValue(v).trim();

  /* ---- squarified layout: items sorted by size descending, rects appended to out as [x, y, w, h, item] ---------- */
  function squarify(items, x, y, w, hh, out) {
    let tot = 0; for (const it of items) tot += it.size;
    if (!(tot > 0) || w <= 0 || hh <= 0) return;
    const k = w * hh / tot, n = items.length;
    let i = 0;
    while (i < n) {
      const short = Math.min(w, hh);
      let rs = 0, mx = 0, mn = Infinity, worst = Infinity, j = i;
      while (j < n) {
        const a = items[j].size * k, ns = rs + a, nmx = Math.max(mx, a), nmn = Math.min(mn, a);
        const wv = Math.max(short * short * nmx / (ns * ns), ns * ns / (short * short * nmn));
        if (j > i && wv > worst) break;
        worst = wv; rs = ns; mx = nmx; mn = nmn; j++;
      }
      const thick = rs / short;
      if (w >= hh) { let yy = y; for (let m = i; m < j; m++) { const hgt = items[m].size * k / thick; out.push([x, yy, thick, hgt, items[m]]); yy += hgt; } x += thick; w -= thick; }
      else { let xx = x; for (let m = i; m < j; m++) { const wid = items[m].size * k / thick; out.push([xx, y, wid, thick, items[m]]); xx += wid; } y += thick; hh -= thick; }
      i = j;
    }
  }

  /* ---- rich tooltips ---------------------------------------------------------------------------------------------- */
  function entryTip(d, i) {
    const name = d.name[i], kind = d.kinds[d.kind[i]], st = d.stored[i], re = d.real[i];
    const rows = [["entry", `#${i}`], ["offset", `0x${hex(d.off[i])}`], ["stored", fmtSize(st)], ["decoded", fmtSize(re)]];
    if (st > 0 && re > st * 1.02) rows.push(["ratio", `${(re / st).toFixed(2)}× (LZSS)`]);
    if (d.grade?.[i]) rows.push(["name grade", d.grade[i]]);
    return { title: name || `anonymous ${d.hash[i]}`, kind, rows, share: re, hint: "click to open" };
  }
  function kindMix(node, acc = new Map()) {
    for (const l of node.leaves || []) acc.set(l.kind, (acc.get(l.kind) || 0) + l.size);
    for (const k of node.kids.values()) kindMix(k, acc);
    return acc;
  }
  function folderTip(node, size, parentSize) {
    const mix = [...kindMix(node)].sort((a, b) => b[1] - a[1]).slice(0, 4);
    return { title: node.name + "/", rows: [["size", fmtSize(size)], ["items", node.count.toLocaleString()], ...mix.map(([k, v]) => [k, `${fmtSize(v)} · ${(100 * v / Math.max(size, 1)).toFixed(0)}%`])], share: size, parent: parentSize, hint: "click to drill in" };
  }
  function renderTip(tip, t) {
    tip.textContent = "";
    if (Array.isArray(t)) { tip.append(h("div", { class: "tt", text: t.join("\n") })); return; }
    const slash = t.title.lastIndexOf("/", t.title.length - 2), dir = slash > 0 ? t.title.slice(0, slash + 1) : "", base = t.title.slice(dir.length);
    tip.append(h("div", { class: "tt-head" }, t.kind ? h("span", { class: "badge kc", style: V.kindStyle(t.kind), text: t.kind }) : null, h("b", { text: base }), dir ? h("div", { class: "tt-dir", text: dir }) : null));
    tip.append(h("dl", { class: "tt-kv" }, ...t.rows.flatMap(([k, v]) => [h("dt", { text: k }), h("dd", { text: v })])));
    if (t.parent) tip.append(h("div", { class: "tt-bar", title: "share of the current view" }, h("i", { style: `width:${Math.max(1, 100 * t.share / t.parent)}%` }), h("span", { text: `${(100 * t.share / t.parent).toFixed(t.share / t.parent < 0.1 ? 2 : 1)}% of this view` })));
    if (t.hint) tip.append(h("div", { class: "tt-hint", text: t.hint }));
  }

  /* ---- model ------------------------------------------------------------------------------------------------------ */
  function leavesOf(S, d) {
    const out = [];
    if (!S.ark) {
      for (const a of V.archives) if (!a.id.startsWith("@")) {
        const p = a.id.split("/");
        out.push({ label: p.pop(), path: p, size: a.size, kind: "ark", key: [a.id], tip: { title: a.id, kind: "ark", rows: [["size", fmtSize(a.size)], ["entries", a.entries.toLocaleString()], ["named", `${a.named.toLocaleString()} (${(100 * a.named / Math.max(a.entries, 1)).toFixed(1)}%)`], ["avg entry", fmtSize(a.size / Math.max(a.entries, 1))]], share: a.size, parent: V.archives.reduce((t, x) => t + (x.id.startsWith("@") ? 0 : x.size), 0), hint: "click to open this archive" },
          act: () => V.go({ ark: a.id, grp: "", mf: "", mode: S.mode }) });
      }
      return out;
    }
    const real = S.sz === "real";
    for (let i = 0; i < d.n; i++) {
      const size = real ? d.real[i] : d.stored[i];
      if (size <= 0) continue;
      const kind = d.kinds[d.kind[i]], name = d.name[i];
      out.push({ label: name ? name.split("/").pop() : d.hash[i], path: S.by === "dir" ? (name ? name.split("/").slice(0, -1) : ["anonymous"]) : [kind], size, kind,
        key: [name, d.hash[i], kind], i,
        tip: entryTip(d, i),
        act: () => V.go({ ark: S.ark, i, off: 0, sel: "", tab: "" }) });
    }
    return out;
  }
  function buildTree(leaves, f) {
    const root = { name: "", kids: new Map(), leaves: [], size: 0, count: 0, hit: 0, hitSize: 0 };
    for (const l of leaves) {
      l.hit = !f || f.test(l.key);
      let n = root; n.size += l.size; n.count++;
      for (const p of l.path) {
        let c = n.kids.get(p);
        if (!c) n.kids.set(p, c = { name: p, kids: new Map(), leaves: [], size: 0, count: 0, hit: 0, hitSize: 0 });
        n = c; n.size += l.size; n.count++;
      }
      n.leaves.push(l);
    }
    (function tally(n) {
      for (const l of n.leaves) if (l.hit) { n.hit++; n.hitSize += l.size; }
      for (const c of n.kids.values()) { tally(c); n.hit += c.hit; n.hitSize += c.hitSize; }
    })(root);
    return root;
  }
  function kindTotals(n, acc) {
    for (const l of n.leaves) acc.set(l.kind, (acc.get(l.kind) || 0) + l.size);
    for (const c of n.kids.values()) kindTotals(c, acc);
    return acc;
  }

  /* ---- linear map data ------------------------------------------------------------------------------------------- */
  function linearModel(d, f) {
    const idx = []; for (let i = 0; i < d.n; i++) if (d.stored[i] > 0) idx.push(i);
    idx.sort((a, b) => d.off[a] - d.off[b]);
    const hit = i => !f || f.test([d.name[i], d.hash[i], d.kinds[d.kind[i]]]);
    let end = 0, gaps = 0, gapBytes = 0;
    for (const i of idx) {
      if (d.off[i] > end) { gaps++; gapBytes += d.off[i] - end; }
      end = Math.max(end, d.off[i] + d.stored[i]);
    }
    if (d.size > end) { gaps++; gapBytes += d.size - end; }
    return { idx, hit, gaps, gapBytes };
  }
  function findAt(d, lm, pos) {
    let lo = 0, hi = lm.idx.length - 1, best = -1;
    while (lo <= hi) { const m = (lo + hi) >> 1; if (d.off[lm.idx[m]] <= pos) { best = m; lo = m + 1; } else hi = m - 1; }
    for (let m = best; m >= 0 && m > best - 8; m--) { const i = lm.idx[m]; if (pos < d.off[i] + d.stored[i]) return i; }
    return -1;
  }

  /* ---- view -------------------------------------------------------------------------------------------------------- */
  V.showMap = async function () {
    const S = V.S, key = [S.ark, S.mode, S.by, S.grp, S.sz].join("|"), box = $("#mapview"), my = ++seq;
    if (built === key && ui) { if (ui.filter.value !== S.mf && document.activeElement !== ui.filter) ui.filter.value = S.mf; ui.draw(); return; }
    built = ""; ro?.disconnect(); ui = null; box.textContent = "";
    let d = null;
    if (S.ark) {
      box.append(h("div", { class: "loading", text: "Loading the table…" }));
      try { d = cache[S.ark] || (cache[S.ark] = await V.api("/api/map", { ark: S.ark })); } catch (e) { if (my === seq) { box.textContent = ""; box.append(h("p", { class: "err", text: e.message })); } return; }
      if (my !== seq) return;
      box.textContent = "";
     
    }
    const mode = S.ark && S.mode === "lin" ? "lin" : "tree", by = S.by === "dir" ? "dir" : "kind", sz = S.sz === "real" ? "real" : "stored";
    const leaves = leavesOf({ ...S, sz }, d);
    const seg = (label, k, cur, opts) => h("span", { class: "seg", role: "group", "aria-label": label }, opts.map(([v, t]) =>
      h("button", { class: "btn" + (cur === v ? " on" : ""), "aria-pressed": cur === v, onclick: () => V.go({ [k]: v }) }, t)));
    const filter = h("input", { type: "text", placeholder: "Filter: text, *glob* or /regex/", "aria-label": "Filter the map", value: S.mf });
    const bar = h("div", { class: "mapbar" });
    if (S.ark) bar.append(seg("Layout", "mode", mode, [["tree", "Treemap"], ["lin", "Linear map"]]));
    if (S.ark && mode === "tree") bar.append(seg("Group by", "by", by, [["kind", "By type"], ["dir", "By folder"]]));
    if (S.ark) bar.append(seg("Size", "sz", sz, [["stored", "Stored"], ["real", "Decoded"]]));
    bar.append(filter);
    const crumbs = h("div", { class: "mapcrumbs", "aria-label": "Breadcrumb" });
    const parts = S.grp ? S.grp.split("/") : [];
    const crumb = (t, go, last) => last ? h("b", { text: t }) : h("button", { onclick: go }, t);
    crumbs.append(crumb("All archives", () => V.go({ ark: "", grp: "", mf: "" }), !S.ark && !parts.length));
    if (S.ark) crumbs.append(...V.pathCrumbs(S.ark, (patch) => () => V.go(Object.assign({ mf: "" }, patch)), !parts.length));
    parts.forEach((p, k) => crumbs.append(" › ", crumb(p, () => V.go({ grp: parts.slice(0, k + 1).join("/") }), k === parts.length - 1)));
    const info = h("div", { class: "mapinfo", "aria-live": "polite" });
    const cv = h("canvas", { role: "img", "aria-label": "Size map" }), tip = h("div", { class: "maptip", hidden: true }), wrap = h("div", { class: "mapbox" }, cv, tip);
    const legend = h("div", { class: "maplegend" });
    box.append(h("h2", { text: S.ark ? `Size map · ${S.ark}` : "Size map · archives" }), bar, crumbs, info, wrap, legend);

    let rects = [], lm = mode === "lin" ? linearModel(d, "") : null, rows = 1, per = 1, tree = null, cur = null;
    const Ws = () => Math.max(280, Math.floor(wrap.clientWidth));

    function draw() {
      const fs = V.S.mf || "", f = V.matcher(fs);
      filter.classList.toggle("bad", !!f?.err); filter.title = f?.err || V.MATCH_HINT;
      const W = Ws(), dpr = window.devicePixelRatio || 1;
      let H;
      if (mode === "lin") {
        lm = linearModel(d, f);
        rows = Math.max(2, Math.min(40, Math.round(d.size / (1 << 20) / 4)));
        per = Math.ceil(d.size / rows); H = rows * ROW_H + 4;
      } else {
        tree = buildTree(leaves, f);
        cur = tree; for (const p of parts) { const c = cur.kids.get(p); if (!c) break; cur = c; }
        H = Math.round(Math.min(Math.max(360, innerHeight - 320), 760));
      }
      cv.width = W * dpr; cv.height = H * dpr; cv.style.height = H + "px";
      const g = cv.getContext("2d"); g.setTransform(dpr, 0, 0, dpr, 0, 0);
      g.fillStyle = css("--panel"); g.fillRect(0, 0, W, H);
      g.font = "11px system-ui, sans-serif"; g.textBaseline = "top";
      const text = dark() ? "#f2f2ee" : "#161614";
      legend.textContent = "";
      const bump = (acc) => [...acc].sort((a, b) => b[1] - a[1]).slice(0, 16).forEach(([k, v]) => legend.append(h("button", { title: `Filter on ${k}`, onclick: () => setFilter(fs.toLowerCase() === k.toLowerCase() ? "" : k) },
        h("span", { class: "swatch", style: `background:${kindColor(k)}` }), `${k} ${fmtSize(v)}`)));
      if (mode === "lin") {
        rects = [];
        g.fillStyle = css("--panel2"); g.fillRect(GUT, 0, W - GUT, H - 4);
        g.fillStyle = css("--muted");
        for (let r = 0; r < rows; r++) g.fillText("0x" + hex(r * per), 4, r * ROW_H + 5);
        const Wp = W - GUT - 1, acc = new Map();
        for (const i of lm.idx) {
          const a = d.off[i], b = a + d.stored[i], ok = lm.hit(i);
          acc.set(d.kinds[d.kind[i]], (acc.get(d.kinds[d.kind[i]]) || 0) + d.stored[i]);
          g.fillStyle = kindColor(d.kinds[d.kind[i]]); g.globalAlpha = ok ? 1 : 0.1;
          for (let r = Math.floor(a / per); r <= Math.floor((b - 1) / per) && r < rows; r++) {
            const x0 = (Math.max(a, r * per) - r * per) / per * Wp, x1 = (Math.min(b, (r + 1) * per) - r * per) / per * Wp;
            g.fillRect(GUT + x0, r * ROW_H + 1, Math.max(1, x1 - x0), ROW_H - 2);
          }
        }
        g.globalAlpha = 1; bump(acc);
        const nh = lm.idx.reduce((s, i) => s + (lm.hit(i) ? 1 : 0), 0);
        info.textContent = `${d.n.toLocaleString()} entries over ${fmtSize(d.size)}, one row = ${fmtSize(per)} · ${lm.gaps.toLocaleString()} gap${lm.gaps === 1 ? "" : "s"} (table, padding, unreferenced) totalling ${fmtSize(lm.gapBytes)}` + (f ? ` · ${nh.toLocaleString()} match "${f}"` : "");
        return;
      }
      const cells = [...cur.kids.values()].map(n => ({ node: n, size: n.size })).concat(cur.leaves.map(l => ({ leaf: l, size: l.size }))).sort((a, b) => b.size - a.size);
      rects = []; squarify(cells, 0, 0, W, H, rects);
      for (const [x, y, w, hgt, c] of rects) {
        if (w < 0.4 || hgt < 0.4) continue;
        const folder = !!c.node, ok = folder ? c.node.hit > 0 : c.leaf.hit;
        g.globalAlpha = ok ? 1 : 0.1;
        const kind = folder ? (by === "kind" && S.ark ? c.node.name : "") : c.leaf.kind;
        g.fillStyle = kind ? kindColor(kind) : css("--panel2");
        const pad = w > 3 && hgt > 3 ? 0.5 : 0;
        g.fillRect(x + pad, y + pad, w - 2 * pad, hgt - 2 * pad);
        if (folder) { g.strokeStyle = css("--muted"); g.lineWidth = 1; g.strokeRect(x + 0.5, y + 0.5, w - 1, hgt - 1); }
        if (w > 46 && hgt > 15) {
          g.save(); g.beginPath(); g.rect(x, y, w - 2, hgt); g.clip(); g.fillStyle = text;
          g.fillText(folder ? c.node.name : c.leaf.label, x + 4, y + 3);
          if (hgt > 30) { g.fillStyle = dark() ? "#d6d6d0" : "#33332f"; g.fillText(folder ? `${fmtSize(c.size)} · ${c.node.count.toLocaleString()}` : fmtSize(c.size), x + 4, y + 16); }
          g.restore();
        }
      }
      g.globalAlpha = 1;
      bump(kindTotals(cur, new Map()));
      const skipped = d ? d.n - leaves.length : 0;
      info.textContent = `${cur.count.toLocaleString()} item${cur.count === 1 ? "" : "s"} · ${fmtSize(cur.size)}` + (skipped && !parts.length ? ` · ${skipped.toLocaleString()} empty entries not drawn` : "") +
        (f?.err ? ` · ${f.err}` : f ? ` · ${cur.hit.toLocaleString()} match "${fs}" (${fmtSize(cur.hitSize)})` : "") + " · click a block to open it, a folder to drill in";
    }

    function setFilter(v) { filter.value = v; V.go({ mf: v }, true); }
    let ft; filter.addEventListener("input", () => { clearTimeout(ft); ft = setTimeout(() => V.go({ mf: filter.value.trim() }, true), 150); });
    filter.addEventListener("keydown", e => e.stopPropagation());

    function hitAt(ev) {
      const r = cv.getBoundingClientRect(), x = ev.clientX - r.left, y = ev.clientY - r.top;
      if (mode === "lin") {
        const row = Math.floor(y / ROW_H);
        if (row < 0 || row >= rows || x < GUT) return null;
        const pos = Math.floor(row * per + (x - GUT) / (r.width - GUT - 1) * per);
        if (pos >= d.size) return null;
        const i = findAt(d, lm, pos);
        if (i < 0) return { x, y, tip: [`gap at 0x${hex(pos)}`, "table, padding or unreferenced bytes"] };
        return { x, y, tip: entryTip(d, i),
          act: () => V.go({ ark: S.ark, i, off: 0, sel: "", tab: "" }) };
      }
      for (let k = rects.length - 1; k >= 0; k--) {
        const [rx, ry, rw, rh, c] = rects[k];
        if (x >= rx && x < rx + rw && y >= ry && y < ry + rh) {
          if (c.node) return { x, y, tip: folderTip(c.node, c.size, cur.size), act: () => V.go({ grp: [...parts, c.node.name].join("/"), mf: "" }) };
          return { x, y, tip: c.leaf.tip, act: c.leaf.act };
        }
      }
      return null;
    }
    let hot = null;
    cv.addEventListener("pointermove", ev => {
      hot = hitAt(ev);
      if (!hot) { tip.hidden = true; return; }
      tip.hidden = false; renderTip(tip, hot.tip);
      const r = wrap.getBoundingClientRect();
      tip.style.left = Math.min(hot.x + 14, r.width - tip.offsetWidth - 4) + "px"; tip.style.top = Math.min(hot.y + 14, r.height - tip.offsetHeight - 4) + "px";
    });
    cv.addEventListener("pointerleave", () => { tip.hidden = true; });
    cv.addEventListener("click", ev => { const t = hitAt(ev); if (t?.act) t.act(); });

    ui = { filter, draw };
    built = key;
    let lastW = 0;
    ro = new ResizeObserver(() => { const w = Ws(); if (w !== lastW && !$("#mapview").hidden) { lastW = w; draw(); } });
    ro.observe(wrap);
    draw();
  };
  new MutationObserver(() => { if (ui && !$("#mapview").hidden) ui.draw(); }).observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
})();
