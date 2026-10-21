"use strict";
/* Hex view: logical sections (/api/sections), record navigation, and the linear minimap of the whole entry. */
(V.hexExtras = V.hexExtras || []).push(extra => {
  const A = extra.api, h = V.h, hex = V.hex, total = A.total;
  const SEC_KINDS = ["lip", "sxet", "fsb", "r0108", "irds", "rdhs", "cxf"], KCOL = { hdr: 0, data: 1, table: 2, extra: 3 };
  const clamp = (x, lo, hi) => Math.max(lo, Math.min(hi, x));
  const hasSec = SEC_KINDS.includes(A.m.kind);
  let secs = [], flat = [], cur = null, curKey = "", nav = null, navText = null, recInput = null, recOf = null, recLab = null, dens = null, startRows = null, startW = 0;
  const f32 = v => !Number.isFinite(v) ? String(v) : v === 0 ? "0" : Math.abs(v) < 1e-4 || Math.abs(v) >= 1e7 ? v.toExponential(2) : String(+v.toPrecision(5));

  /* ---- section model ---- */
  const topAt = o => { let lo = 0, hi = secs.length - 1, r = -1; while (lo <= hi) { const mid = (lo + hi) >> 1; if (secs[mid].off <= o) { r = mid; lo = mid + 1; } else hi = mid - 1; } return r >= 0 && o < secs[r].off + secs[r].len ? secs[r] : null; };
  const recRange = (s, i) => s.stride ? [s.off + i * s.stride, s.off + (i + 1) * s.stride] : s.recs ? [s.recs[i][0], s.recs[i][0] + s.recs[i][1]] : null;
  const recCount = s => s.stride ? Math.floor(s.len / s.stride) : s.recs ? s.recs.length : 0;
  const recIndex = (s, o) => {
    if (s.stride) return clamp(Math.floor((o - s.off) / s.stride), 0, recCount(s) - 1);
    if (!s.recs) return -1;
    let lo = 0, hi = s.recs.length - 1, r = -1;
    while (lo <= hi) { const mid = (lo + hi) >> 1; if (s.recs[mid][0] <= o) { r = mid; lo = mid + 1; } else hi = mid - 1; }
    return r >= 0 && o < s.recs[r][0] + s.recs[r][1] ? r : -1;
  };
  const locate = o => {
    const top = topAt(o); if (!top) return null;
    const child = (top.children || []).find(c => o >= c.off && o < c.off + c.len) || null;
    const s = child && !child.stride && !child.recs ? child : top, rs = top.stride || top.recs ? top : null;
    const i = rs ? recIndex(rs, o) : -1;
    return { top, child, s, rs, i };
  };
  const secTitle = (s, i) => (s.rtitle && i >= 0 ? `${s.rtitle} ${i}${s.labels && s.labels[i] ? " “" + s.labels[i] + "”" : ""} of ${recCount(s)} in ` : "") + s.title;
  const rangeText = s => `0x${s.off.toString(16)}–0x${(s.off + s.len).toString(16)} (${s.len.toLocaleString()} B)`;
  extra.sectionName = o => { const l = locate(o); return l ? secTitle(l.rs || l.s, l.rs ? l.i : -1) : ""; };

  /* ---- navigation ---- */
  const refOffset = () => {
    const [a, , , c] = A.sel, f = A.firstF(), vis = A.scroller.clientHeight / 20;
    if (c >= 0 && c / A.W >= f - 1 && c / A.W <= f + vis + 1) return c;
    return Math.floor(f) * A.W;
  };
  const goSection = s => { A.select(s.off, s.off, false); A.scrollToRowF(Math.floor(s.off / A.W)); };
  const goRecord = (s, i) => {
    i = clamp(i, 0, recCount(s) - 1); const r = recRange(s, i); if (!r) return;
    A.select(r[0], r[0], false); A.scrollToRowF(Math.floor(r[0] / A.W) - 1);
  };
  const stepSection = d => {
    if (!flat.length) return false;
    const ref = A.sel[3] >= 0 ? A.sel[3] : refOffset();
    const t = d > 0 ? flat.find(s => s.off > ref) : [...flat].reverse().find(s => s.off < ref);
    if (t) goSection(t); else V.toast(d > 0 ? "Last section" : "First section");
    return true;
  };
  const stepRecord = d => {
    const l = locate(refOffset()); if (!l || !l.rs) { V.toast("Not inside a record section"); return true; }
    const n = recCount(l.rs), i = clamp((l.i < 0 ? (d > 0 ? -1 : n) : l.i) + d, 0, n - 1);
    goRecord(l.rs, i); return true;
  };
  extra.hook("hexKey", e => {
    if (!flat.length) return false;
    if (e.key === "]") return stepSection(1); if (e.key === "[") return stepSection(-1);
    if (e.key === ".") return stepRecord(1); if (e.key === ",") return stepRecord(-1);
    return false;
  });

  /* ---- margin: section titles, fields of the current record ---- */
  const rebuild = () => { A.rebuildItems(); A.place(); A.schedule(); };
  extra.rowClass = r => {
    if (startW !== A.W) { startW = A.W; startRows = new Set(secs.map(s => Math.floor(s.off / A.W))); }
    let c = startRows && startRows.has(r) ? " sec0" : "";
    if (cur && cur.top && r >= Math.floor(cur.top.off / A.W) && r <= Math.floor((cur.top.off + cur.top.len - 1) / A.W)) c += " secin";
    return c;
  };
  extra.tipExtra = o => { const l = locate(o); return l ? `\n${secTitle(l.rs || l.s, l.rs ? l.i : -1)}` : ""; };
  async function refreshRecord() {
    const l = locate(refOffset()), key = l ? `${l.top.id}:${l.i}` : "";
    cur = l;
    if (key === curKey) { paintNav(); return; }
    curKey = key;
    const my = ++seq;
    let rec = null, dyn = [];
    if (l && l.rs && l.i >= 0) {
      const r = recRange(l.rs, l.i); rec = r;
      const stat = A.fields.some(f => f.off < r[1] && f.off + f.len > r[0]);
      if (l.rs.rfields && !stat && r[1] - r[0] <= 512) {
        const buf = await A.readSmall(r[0], r[1] - r[0]);
        if (my !== seq || !V.alive(A.token)) return;
        dyn = l.rs.rfields.filter(f => f[0] + f[1] <= buf.length).map(([o, len, label, t], k) => {
          const f = { off: r[0] + o, len, label, t, k: A.fields.length + k, c: k % 6 };
          f.text = `${label} = ${recValueOf(buf, o, f)}`; return f;
        });
      }
    }
    extra.rec = rec; extra.dyn = dyn;
    paintNav(); rebuild();
  }
  let seq = 0;
  const recValueOf = (buf, o, f) => {
    const dv = new DataView(buf.buffer, buf.byteOffset + o, f.len), t = f.t;
    if (t === "u8") return f.len === 2 ? `${dv.getUint8(0)}, ${dv.getUint8(1)}` : String(dv.getUint8(0));
    const n = f.len / 4, one = k => t.startsWith("f32") ? f32(dv.getFloat32(4 * k, true)) : dv.getUint32(4 * k, true) === 0xFFFFFFFF ? "-" : String(dv.getUint32(4 * k, true));
    return Array.from({ length: n }, (_, k) => one(k)).join(", ");
  };
  extra.fieldText = o => { const l = locate(o); return l ? secTitle(l.rs || l.s, l.rs ? l.i : -1) : ""; };

  /* ---- navigation bar ---- */
  function buildNav() {
    navText = h("span", { class: "nt" });
    recInput = h("input", { type: "text", "aria-label": "Record number", size: "5", inputmode: "numeric", onkeydown: e => { e.stopPropagation(); if (e.key === "Enter") { const l = cur && cur.rs; const n = parseInt(recInput.value, 10); if (l && Number.isFinite(n)) goRecord(l, n); A.scroller.focus(); } else if (e.key === "Escape") { A.scroller.focus(); } } });
    recLab = h("span", { class: "muted" });
    const prevB = h("button", { class: "btn", "aria-label": "Previous record", title: "Previous record ( , )", onclick: () => stepRecord(-1) }, "‹"), nextB = h("button", { class: "btn", "aria-label": "Next record", title: "Next record ( . )", onclick: () => stepRecord(1) }, "›");
    recOf = h("span", { class: "rec", hidden: true }, recLab, prevB, recInput, h("span", { class: "muted", id: "recof" }), nextB);
    const menuBtn = h("button", { class: "btn", "aria-haspopup": "menu", title: "Jump to a section ( [ previous, ] next )", onclick: e => {
      const r = e.currentTarget.getBoundingClientRect();
      A.openMenu(r.left, r.bottom + 4, flat.map(s => ({ label: `${" ".repeat(s.depth)}${s.title}${s.n ? ` · ${s.n}` : ""}`, hint: "0x" + s.off.toString(16), run: () => goSection(s) })));
    } }, "Sections ▾");
    nav = h("div", { class: "hexnav", "aria-label": "Sections" }, menuBtn, navText, recOf);
    A.panel.insertBefore(nav, A.body);
  }
  function paintNav() {
    if (!nav) return;
    if (!flat.length) { navText.textContent = hasSec ? "No logical section is decoded for this entry." : ""; recOf.hidden = true; return; }
    const l = cur;
    if (!l) { navText.textContent = `${secs.length} sections · ${Math.round(100 * secs.reduce((x, s) => x + s.len, 0) / total)}% of the bytes explained`; recOf.hidden = true; return; }
    const s = l.child || l.top;
    navText.textContent = `${s.title} · ${rangeText(s)}${s.stride ? ` · ${recCount(s)} × 0x${s.stride.toString(16)}` : ""}`;
    navText.title = navText.textContent;
    const r = l.rs;
    recOf.hidden = !r;
    if (r) { recLab.textContent = r.rtitle; recInput.value = l.i >= 0 ? l.i : ""; recOf.querySelector("#recof").textContent = `of ${recCount(r)}`; }
  }

  /* ---- minimap ---- */
  const mini = h("div", { class: "hexmini", role: "img", "aria-label": "Map of the whole entry: density of non-zero bytes, sections, search matches, bookmarks, visible window" });
  const cv = h("canvas"), mtip = h("div", { class: "hextip", role: "tooltip" });
  mini.append(cv); A.body.append(mini); document.body.append(mtip);
  const css = () => { const st = getComputedStyle(document.documentElement); return n => st.getPropertyValue(n).trim(); };
  function drawMini() {
    const dpr = devicePixelRatio || 1, Wd = Math.round(mini.clientWidth * dpr), Hd = Math.round(mini.clientHeight * dpr);
    if (!Wd || !Hd) return;
    if (cv.width !== Wd || cv.height !== Hd) { cv.width = Wd; cv.height = Hd; }
    const c = cv.getContext("2d"), v = css(), Y = o => o / total * Hd;
    c.clearRect(0, 0, Wd, Hd);
    if (dens) { c.fillStyle = v("--muted"); c.globalAlpha = .35; for (let y = 0; y < Hd; y++) { const w = dens[Math.min(dens.length - 1, Math.floor(y / Hd * dens.length))] / 255 * Wd * .6; if (w >= .5) c.fillRect(0, y, w, 1); } c.globalAlpha = 1; }
    const col = k => v(`--f${(k % 6) + 1}`);
    for (const s of secs) {
      const y0 = Y(s.off), hh = Math.max(2 * dpr, Y(s.len));
      c.fillStyle = col(KCOL[s.kind] ?? 0); c.fillRect(Wd * .7, y0, Wd * .3, hh);
      for (const k of s.children || []) { c.fillStyle = col(1); c.fillRect(Wd * .76, Y(k.off), Wd * .2, Math.max(1, Y(k.len))); }
      c.fillStyle = v("--line"); c.fillRect(0, Math.round(y0), Wd, 1);
    }
    if (A.avail < total) { // bytes the static copy does not carry: greyed and hatched, so that the map shows what can really be read
      const y = Y(A.avail), hh = Hd - y;
      c.fillStyle = v("--bg"); c.globalAlpha = .75; c.fillRect(0, y, Wd, hh); c.globalAlpha = 1;
      c.strokeStyle = v("--muted"); c.globalAlpha = .55; c.lineWidth = dpr; c.beginPath();
      for (let x = -hh; x < Wd; x += 6 * dpr) { c.moveTo(x, Hd); c.lineTo(x + hh, y); }
      c.save(); c.beginPath(); c.rect(0, y, Wd, hh); c.clip(); c.stroke(); c.restore(); c.globalAlpha = 1;
      c.fillStyle = v("--line"); c.fillRect(0, Math.round(y), Wd, 1);
    }
    const hits = extra.find && extra.find.hits;
    if (hits && hits.length) { c.fillStyle = "#ff9800"; const seen = new Set(); for (let i = 0; i < hits.length; i++) { const y = Math.floor(Y(hits[i])); if (!seen.has(y)) { seen.add(y); c.fillRect(Wd * .6, y, Wd * .1, Math.max(2, dpr)); } } }
    c.fillStyle = v("--accent");
    for (const b of extra.bookmarks) c.fillRect(0, Y(b.o), Wd, Math.max(2, dpr));
    const [a, b] = A.sel;
    if (a >= 0) { c.globalAlpha = .9; c.fillRect(0, Y(a), Wd, Math.max(2 * dpr, Y(b - a))); c.globalAlpha = 1; }
    const f = A.firstF(), top = f * A.W, vh = A.scroller.clientHeight / 20 * A.W;
    c.fillStyle = v("--accent"); c.globalAlpha = .16; c.fillRect(0, Y(top), Wd, Math.max(3 * dpr, Y(vh))); c.globalAlpha = 1;
    c.strokeStyle = v("--accent"); c.lineWidth = dpr; c.strokeRect(dpr / 2, Y(top) + dpr / 2, Wd - dpr, Math.max(3 * dpr, Y(vh)) - dpr);
  }
  let mraf = 0;
  const miniSoon = () => { if (!mraf) mraf = requestAnimationFrame(() => { mraf = 0; if (V.alive(A.token)) drawMini(); }); };
  const offAt = e => { const r = mini.getBoundingClientRect(); return clamp(Math.floor((e.clientY - r.top) / r.height * total), 0, total - 1); };
  const navTo = e => A.scrollToRowF(offAt(e) / A.W - A.scroller.clientHeight / 40);
  let dragging = false;
  mini.addEventListener("pointerdown", e => { if (e.button !== 0) return; dragging = true; mini.setPointerCapture(e.pointerId); navTo(e); });
  mini.addEventListener("pointermove", e => {
    if (dragging) navTo(e);
    const o = offAt(e), l = locate(o);
    mtip.textContent = `0x${hex(o)} · ${o}` + (l ? `\n${secTitle(l.rs || l.s, l.rs ? l.i : -1)}` : "");
    mtip.classList.add("show"); mtip.style.left = Math.max(4, e.clientX - mtip.offsetWidth - 12) + "px"; mtip.style.top = clamp(e.clientY - 12, 4, innerHeight - mtip.offsetHeight - 4) + "px";
  });
  mini.addEventListener("pointerup", () => { dragging = false; });
  mini.addEventListener("pointerleave", () => mtip.classList.remove("show"));
  new ResizeObserver(miniSoon).observe(mini);
  A.cleanups.push(() => { mtip.remove(); cancelAnimationFrame(mraf); });
  extra.hook("render", () => { miniSoon(); if (secs.length) refreshRecord(); }); extra.hook("find", miniSoon); extra.hook("bookmarks", miniSoon);
  extra.hook("select", () => { miniSoon(); if (secs.length) refreshRecord(); });
  new MutationObserver(miniSoon).observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });

  async function scanDensity() {
    if (total > 48 << 20) return;
    const NB = 1024, lim = A.avail ?? total, bs = Math.max(1, Math.ceil(total / NB)), cnt = new Uint32Array(NB), nz = new Uint32Array(NB), d = new Uint8Array(NB), SEG = 1 << 20;
    for (let p = 0; p < lim; p += SEG) {
      const buf = await A.readRange(p, Math.min(lim, p + SEG));
      if (!V.alive(A.token)) return;
      for (let i = 0, bk = Math.floor(p / bs); i < buf.length;) {
        const end = Math.min(buf.length, (bk + 1) * bs - p);
        let z = 0; for (let j = i; j < end; j++) if (buf[j]) z++;
        cnt[bk] += end - i; nz[bk] += z; i = end; if (p + i >= (bk + 1) * bs) bk++;
      }
      for (let k = 0; k < NB; k++) d[k] = cnt[k] ? Math.round(255 * nz[k] / cnt[k]) : 0;
      dens = d.slice(); miniSoon();
    }
  }

  extra.hook("start", async () => {
    scanDensity();
    if (!hasSec) { drawMini(); return; }
    buildNav(); paintNav();
    try {
      const r = await V.api("/api/sections", { ark: A.m.ark, i: A.m.i });
      if (!V.alive(A.token)) return;
      secs = r.sections;
      flat = []; secs.forEach(s => { s.depth = 0; flat.push(s); (s.children || []).forEach(c => { c.depth = 1; flat.push(c); }); });
      extra.items = secs.map(s => ({ kind: "s", off: s.off, len: s.len, text: s.title + (s.n ? ` · ${s.n} × ${s.stride ? "0x" + s.stride.toString(16) : "records"}` : ""), k: -1000 - s.id, c: KCOL[s.kind] ?? 0, title: `${s.title} · ${rangeText(s)}` }));
      startW = 0; curKey = "~"; await refreshRecord(); rebuild(); drawMini();
    } catch (e) { if (nav) navText.textContent = "Sections unavailable: " + e.message; }
  });
});
