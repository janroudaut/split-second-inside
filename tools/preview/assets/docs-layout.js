"use strict";
/* docsify plugin: a table with an Offset and a Size column (a file or memory layout) gets an interactive SVG map above it:
   one block per row, hover for the contents, click to jump to the row, "to scale" or "balanced" widths. The table stays the source. */
(() => {
  const NS = "http://www.w3.org/2000/svg";
  const num = s => {
    const t = (s || "").replace(/[,_\s]/g, "");
    const hx = /0x[0-9a-f]+/i.exec(t);
    if (hx) return parseInt(hx[0], 16);
    const d = /^\D*(\d+)/.exec(t);
    return d ? parseInt(d[1], 10) : NaN;
  };
  const hex = n => "0x" + n.toString(16);
  const col = (heads, re) => heads.findIndex(h => re.test(h));
  const svg = (tag, attrs, ...kids) => { const e = document.createElementNS(NS, tag); for (const [k, v] of Object.entries(attrs || {})) e.setAttribute(k, v); e.append(...kids); return e; };

  const rowsOf = t => {
    const heads = [...t.tHead?.rows[0]?.cells || t.rows[0].cells].map(c => c.textContent.trim().toLowerCase());
    const io = col(heads, /^(offset|off)$/), is = col(heads, /^(size|len|length|bytes|stored|bytes each)$/);
    if (io < 0) return null;
    const inn = heads.findIndex((h, i) => i !== io && i !== is && /^(node|name|field|section|part|what|entry|record|block|label|member|object|use|kind|type)$/.test(h));
    const name = inn >= 0 ? inn : heads.findIndex((h, i) => i !== io && i !== is);
    if (is < 0 && name < 0) return null;
    const ic = heads.findIndex((h, i) => i !== io && i !== is && i !== name && /^(contents|content|meaning|notes?|description|holds|detail|what it holds)$/.test(h));
    const body = [...t.tBodies].flatMap(b => [...b.rows]);
    const rows = body.map(tr => {
      const c = tr.cells;
      return { tr, off: num(c[io]?.textContent), size: is >= 0 ? num(c[is]?.textContent) : NaN, sizeless: is < 0, name: (c[name]?.textContent || "").trim().replace(/\s+/g, " "), info: ic >= 0 ? (c[ic]?.textContent || "").trim().replace(/\s+/g, " ") : "" };
    });
    const ok = rows.length >= 3 && rows.filter(r => Number.isFinite(r.off)).length === rows.length;
    if (!ok) return null;
    if (is < 0) { // offsets only (a struct): each field runs to the next one, the last gets the median step; keep only increasing offsets
      const inc = rows.filter((r, i) => i === 0 || r.off > rows[i - 1].off);
      if (inc.length < 4 || inc.length < rows.length * 0.8) return null;
      const steps = inc.slice(1).map((r, i) => r.off - inc[i].off).sort((a, b) => a - b), med = steps[Math.floor(steps.length / 2)] || 4;
      inc.forEach((r, i) => { r.size = i + 1 < inc.length ? inc[i + 1].off - r.off : med; r.derived = true; });
      return inc;
    }
    return rows;
  };

  const blocks = rows => {
    const out = [];
    let end = 0;
    rows.forEach((r, i) => {
      let size = r.size;
      if (!Number.isFinite(size)) { const nx = rows.slice(i + 1).find(x => x.off > r.off); size = nx ? nx.off - r.off : NaN; r.derived = true; }
      if (!Number.isFinite(size) || size <= 0) return;
      if (r.off < end) return;
      if (r.off > end && out.length) out.push({ gap: true, off: end, size: r.off - end });
      out.push({ ...r, size });
      end = r.off + size;
    });
    return out.length >= 3 && out.filter(b => !b.gap).length >= 3 ? out : null;
  };

  const build = (t, rows) => {
    const bl = blocks(rows);
    if (!bl) return;
    const wrap = Object.assign(document.createElement("figure"), { className: "lm" });
    const bar = Object.assign(document.createElement("div"), { className: "lm-bar" });
    const tip = Object.assign(document.createElement("div"), { className: "lm-tip", hidden: true });
    let mode = "balanced";
    const total = bl.reduce((a, b) => a + b.size, 0), W = 1000, H = 54, GAP = 2;
    const draw = () => {
      const wts = bl.map(b => (mode === "balanced" ? Math.sqrt(b.size) : b.size));
      const sum = wts.reduce((a, b) => a + b, 0), avail = W - GAP * (bl.length - 1), min = 4;
      let ws = wts.map(w => Math.max(min, (w / sum) * avail));
      const scale = avail / ws.reduce((a, b) => a + b, 0);
      ws = ws.map(w => w * scale);
      const g = svg("svg", { viewBox: `0 0 ${W} ${H + 16}`, preserveAspectRatio: "none", role: "img", "aria-label": `Layout map: ${bl.filter(b => !b.gap).length} blocks, ${total.toLocaleString("en")} bytes` });
      let x = 0, k = 0;
      bl.forEach((b, i) => {
        const w = ws[i], fill = b.gap ? "lm-gap" : "lm-c" + (k++ % 8);
        const r = svg("rect", { x, y: 0, width: w, height: H, class: "lm-b " + fill, "data-i": i });
        g.append(r);
        if (!b.gap && w > 52) {
          const t = svg("text", { x: x + 6, y: 21, class: "lm-t" }); t.textContent = b.name.length * 7.2 > w - 10 ? b.name.slice(0, Math.max(2, Math.floor((w - 12) / 7.2) - 1)) + "…" : b.name;
          const s = svg("text", { x: x + 6, y: 40, class: "lm-s" }); s.textContent = b.size.toLocaleString("en") + " B";
          g.append(t, s);
        }
        if (w > 44) { const o = svg("text", { x: x + 2, y: H + 12, class: "lm-o" }); o.textContent = hex(b.off); g.append(o); }
        r.addEventListener("pointermove", e => show(e, b));
        r.addEventListener("pointerleave", () => { tip.hidden = true; b.tr?.classList.remove("lm-hl"); });
        r.addEventListener("click", () => b.tr && (b.tr.scrollIntoView({ block: "center", behavior: "smooth" }), b.tr.classList.add("lm-flash"), setTimeout(() => b.tr.classList.remove("lm-flash"), 1400)));
        x += w + GAP;
      });
      bar.replaceChildren(g);
    };
    const show = (e, b) => {
      tip.hidden = false;
      tip.replaceChildren(Object.assign(document.createElement("b"), { textContent: b.gap ? "not in the table" : b.name }), document.createElement("br"),
        document.createTextNode(`${hex(b.off)} · ${b.off.toLocaleString("en")}, ${b.size.toLocaleString("en")} bytes${b.derived ? " (to the next row)" : ""}${total ? ` · ${(100 * b.size / total).toFixed(b.size / total < 0.1 ? 1 : 0)}%` : ""}`));
      if (b.info) tip.append(document.createElement("br"), Object.assign(document.createElement("span"), { textContent: b.info.length > 190 ? b.info.slice(0, 187) + "…" : b.info }));
      const r = wrap.getBoundingClientRect();
      tip.style.left = Math.max(0, Math.min(e.clientX - r.left + 12, r.width - 340)) + "px"; tip.style.top = (e.clientY - r.top + 14) + "px";
      b.tr?.classList.add("lm-hl");
    };
    const btn = (label, m) => { const b = Object.assign(document.createElement("button"), { type: "button", textContent: label, className: "lm-mode" }); b.onclick = () => { mode = m; draw(); wrap.querySelectorAll(".lm-mode").forEach(x => x.classList.toggle("on", x === b)); }; if (m === mode) b.classList.add("on"); return b; };
    const ctl = Object.assign(document.createElement("div"), { className: "lm-ctl" });
    const addSamples = list => {
      if (!list || !list.length) return;
      const sel = Object.assign(document.createElement("select"), { className: "lm-samples", title: "Entries this page cites, opened in the data viewer" });
      sel.append(Object.assign(document.createElement("option"), { textContent: `Samples in the viewer (${list.length})`, value: "" }), ...list.map(x => Object.assign(document.createElement("option"), { textContent: x.label, value: x.href, title: x.title })));
      sel.onchange = () => { if (sel.value) location.href = new URL(sel.value, location.href.replace(/#.*/, "")).href; sel.value = ""; };
      ctl.append(sel);
    };
    samples().then(m => { const k = (location.hash.replace(/^#\/?/, "").split("?")[0] || "README"); addSamples(m[k + ".md"] || m[k.replace(/\/[^/]+$/, "") + ".md"]); });
    ctl.append(Object.assign(document.createElement("span"), { textContent: `${total.toLocaleString("en")} bytes · widths:` }), btn("balanced", "balanced"), btn("to scale", "linear"));
    wrap.append(ctl, bar, tip);
    draw();
    t.before(wrap);
    // hovering a row lights its block
    for (const [i, b] of bl.entries()) if (b.tr) { b.tr.addEventListener("pointerenter", () => bar.querySelector(`rect[data-i="${i}"]`)?.classList.add("hl")); b.tr.addEventListener("pointerleave", () => bar.querySelector(`rect[data-i="${i}"]`)?.classList.remove("hl")); }
  };

  let samplesP = null;
  const samples = () => samplesP || (samplesP = fetch("samples.json").then(r => (r.ok ? r.json() : {})).catch(() => ({})));
  const decorate = () => {
    for (const t of document.querySelectorAll(".markdown-section table")) {
      if (t.dataset.lm) continue;
      t.dataset.lm = "1";
      const rows = rowsOf(t);
      if (rows) build(t, rows);
    }
  };
  window.$docsify = window.$docsify || {};
  window.$docsify.plugins = (window.$docsify.plugins || []).concat(hook => hook.doneEach(() => setTimeout(decorate, 300)));
})();
