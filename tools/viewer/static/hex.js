"use strict";
/* Hex view: virtualised dump (fixed-height rows), annotation margin, selection, copy, go to, inspector. */
(() => {
const { h, $, hex } = V;
const RH = 20, CHUNK = 1 << 16, MAXH = 8e6, MAXCOPY = 4 << 20, MAXDROP = 5, GAP = 3;
const H2 = Array.from({ length: 256 }, (_, i) => i.toString(16).padStart(2, "0"));
const asc = v => v >= 32 && v < 127 ? String.fromCharCode(v) : ".";
const escHtml = v => v === 38 ? "&amp;" : v === 60 ? "&lt;" : v === 62 ? "&gt;" : String.fromCharCode(v);
const store = {
  get(k, d) { try { const v = localStorage.getItem(k); return v == null ? d : JSON.parse(v); } catch (e) { return d; } },
  set(k, v) { try { localStorage.setItem(k, JSON.stringify(v)); } catch (e) { /* storage blocked */ } },
};
const clamp = (x, lo, hi) => Math.max(lo, Math.min(hi, x));
const f32s = v => !Number.isFinite(v) ? String(v) : v === 0 ? "0" : Math.abs(v) < 1e-4 || Math.abs(v) >= 1e7 ? v.toExponential(2) : String(+v.toPrecision(6));
const TYPE_LEN = { u8: 1, u32: 4, i32: 4, f32: 4, f32x3: 12, f32x4: 16, u32x4: 16 };

function recValue(buf, o, f) {
  const dv = new DataView(buf.buffer, buf.byteOffset + o, f.len);
  const t = f.t, n = t === "u32x4" ? 4 : t === "f32x3" ? 3 : t === "f32x4" ? 4 : 1;
  if (t === "u8") return f.len === 2 ? `${dv.getUint8(0)}, ${dv.getUint8(1)}` : String(dv.getUint8(0));
  const one = k => t.startsWith("f32") ? f32s(dv.getFloat32(4 * k, true)) : t === "i32" ? String(dv.getInt32(4 * k, true)) : dv.getUint32(4 * k, true) === 0xFFFFFFFF ? "-" : String(dv.getUint32(4 * k, true));
  return n === 1 ? one(0) : Array.from({ length: n }, (_, k) => one(k)).join(", ");
}

V.renderHex = async function (panel, m, token) {
  const total = m.size, S = V.S;
  const avail = m.static ? Math.min(total, m.static.rawlen) : total; // a static copy publishes only a prefix of some entries
  if (total === 0) { panel.append(h("p", { class: "muted", text: "Empty entry." })); return; }
  const prefs = Object.assign({ w: 0, g: 8, be: false, runs: true, marg: true }, store.get("ssv-hex", {}));
  const savePrefs = () => store.set("ssv-hex", prefs);
  if ([8, 16, 32].includes(+S.w)) prefs.w = +S.w;
  const fields = (m.fields || []).map((f, k) => Object.assign({}, f, { k, c: k % 6, text: `${f.label} · ${f.t || "raw"} = ${V.fieldValue(f)}` }));
  const groups = m.groups || [];
  const allF = () => extra.dyn && extra.dyn.length ? fields.concat(extra.dyn) : fields;
  const fOf = k => k < fields.length ? fields[k] : extra.dyn[k - fields.length];

  /* ---- DOM ---- */
  const tool = h("div", { class: "tool hextool" });
  const content = h("div", { class: "hexcontent" });
  const layer = h("div", { class: "hexlayer" });
  const rowsEl = h("div", { class: "hexrows" });
  const margEl = h("div", { class: "hexmarg" });
  const probe = h("span", { class: "hexprobe", "aria-hidden": "true", text: "0".repeat(100) });
  layer.append(rowsEl, margEl, probe); content.append(layer);
  const scroller = h("div", { class: "hexwrap", tabindex: "0", role: "group", "aria-label": "Hexadecimal dump: arrows move the byte cursor, Shift extends, Page Up and Down, Home and End, Ctrl+Home and Ctrl+End, Ctrl+C copies hex, Escape clears" }, content);
  const body = h("div", { class: "hexbody" }, scroller);
  const tip = h("div", { class: "hextip", role: "tooltip" });
  const inspField = h("div", { class: "selfield muted" });
  const inspGrid = h("div", { class: "selgrid" });
  const inspAct = h("div", { class: "selact" });
  const insp = h("div", { class: "selinfo", "aria-live": "polite" }, h("div", { class: "selvals" }, inspField, inspGrid), inspAct);
  panel.append(tool, body, insp);
  document.body.append(tip);

  /* ---- data: 64 KiB chunks fetched on demand ---- */
  const chunks = new Map();
  let raf = 0;
  const schedule = () => { if (!raf) raf = requestAnimationFrame(render); };
  const loadChunk = idx => {
    const have = chunks.get(idx);
    if (have) return have instanceof Uint8Array ? Promise.resolve(have) : have;
    if (idx * CHUNK >= avail) { const none = new Uint8Array(0); chunks.set(idx, none); return Promise.resolve(none); }
    const p = V.api("/api/raw", { ark: m.ark, i: m.i, off: idx * CHUNK, len: Math.min(CHUNK, avail - idx * CHUNK) }, "buf")
      .then(b => { const u = new Uint8Array(b); chunks.set(idx, u); return u; }, e => { chunks.delete(idx); V.toast("Read failed: " + e.message); return new Uint8Array(0); });
    chunks.set(idx, p);
    return p;
  };
  const byteAt = o => { const c = chunks.get(o >>> 16); return c instanceof Uint8Array && (o & 0xffff) < c.length ? c[o & 0xffff] : -1; };
  const ensure = (a, b) => {
    const need = [];
    for (let c = (a >>> 16) - 1; c <= (b >>> 16) + 1; c++) if (c >= 0 && c * CHUNK < total && !chunks.has(c)) need.push(c);
    if (need.length) Promise.all(need.map(loadChunk)).then(() => { if (V.alive(token)) schedule(); });
    if (chunks.size > 96) {
      const mid = a >>> 16;
      [...chunks.keys()].sort((x, y) => Math.abs(y - mid) - Math.abs(x - mid)).slice(0, chunks.size - 64).forEach(k => { if (chunks.get(k) instanceof Uint8Array) chunks.delete(k); });
    }
  };
  const readSmall = async (o, n) => {
    n = Math.min(n, total - o);
    for (let c = o >>> 16; c <= (o + n - 1) >>> 16; c++) await loadChunk(c);
    const out = new Uint8Array(Math.max(0, n));
    for (let i = 0; i < n; i++) out[i] = Math.max(0, byteAt(o + i));
    return out;
  };
  const readRange = async (a, b) => {
    const out = new Uint8Array(b - a);
    for (let p = a; p < b; p += 4 << 20) out.set(new Uint8Array(await V.api("/api/raw", { ark: m.ark, i: m.i, off: p, len: Math.min(4 << 20, b - p) }, "buf")), p - a);
    return out;
  };

  /* ---- layout ---- */
  let cw = 7.5, W = 16, G = prefs.g, rows = 0, dumpW = 0, margX = 0, margW = 0, margOn = false, contentW = 0, items = [], placed = [], bySlot = new Map(), virtH = 0;
  const gapsFor = (w, g) => Math.floor((w - 1) / g);
  const dumpWidthFor = (w, g) => cw * (10 + 3 * w + gapsFor(w, g) + 1.5 + w + 1);
  const mctx = document.createElement("canvas").getContext("2d");
  mctx.font = '11px system-ui, -apple-system, "Segoe UI", sans-serif';
  function layout(keepTop = true) {
    const topOff = keepTop ? Math.floor(firstF()) * W : (S.off || 0);
    cw = probe.getBoundingClientRect().width / 100 || 7.5;
    const cwid = scroller.clientWidth;
    G = prefs.g;
    W = prefs.w || ([32, 16, 8].find(w => dumpWidthFor(w, G) + (prefs.marg ? 190 : 0) <= cwid) || [32, 16, 8].find(w => dumpWidthFor(w, G) <= cwid) || 8);
    dumpW = dumpWidthFor(W, G);
    margX = dumpW + 16;
    margOn = prefs.marg && cwid - margX - 6 >= 150;
    margW = margOn ? cwid - margX - 6 : 0;
    contentW = margOn ? Math.max(cwid, margX + margW) : Math.max(cwid, dumpW);
    rows = Math.ceil(total / W);
    virtH = Math.min(rows * RH, MAXH);
    content.style.height = Math.max(virtH, scroller.clientHeight) + "px";
    layer.style.width = contentW + "px"; layer.style.height = scroller.clientHeight + "px";
    layer.style.setProperty("--dw", dumpW + "px");
    place();
    scrollToRowF(topOff / W);
  }
  /* margin items: every annotation sits on its own row when it fits; otherwise it moves to one of the next MAXDROP rows that has room (never pushes the dump) */
  function place() {
    placed = []; bySlot = new Map();
    if (!margOn) return;
    const all = items.slice().sort((x, y) => x.off - y.off || (y.kind === "g") - (x.kind === "g"));
    const used = new Map();
    for (const it of all) {
      const row = Math.floor(it.off / W);
      const w = Math.min(margW, Math.ceil(mctx.measureText(it.text).width) + 15);
      let slot = -1;
      for (let s = row; s <= row + MAXDROP; s++) if ((used.get(s) || 0) + w + GAP <= margW) { slot = s; break; }
      if (slot < 0) { slot = row; for (let s = row + 1; s <= row + MAXDROP; s++) if ((used.get(s) || 0) < (used.get(slot) || 0)) slot = s; }
      used.set(slot, (used.get(slot) || 0) + w + GAP);
      const p = { it, row, slot, k: (bySlot.get(slot) || []).length };
      placed.push(p);
      (bySlot.get(slot) || bySlot.set(slot, []).get(slot)).push(p);
    }
  }
  const clientH = () => scroller.clientHeight;
  function firstF() {
    const ch = clientH(), vis = ch / RH;
    if (rows <= vis) return 0;
    const maxS = virtH - ch;
    return maxS <= 0 ? 0 : clamp(scroller.scrollTop / maxS, 0, 1) * (rows - vis);
  }
  function scrollToRowF(rf) {
    const ch = clientH(), vis = ch / RH;
    if (rows <= vis) { scroller.scrollTop = 0; return; }
    scroller.scrollTop = clamp(rf / (rows - vis), 0, 1) * (virtH - ch);
  }
  const ensureVisible = o => {
    const r = Math.floor(o / W), f = firstF(), vis = clientH() / RH;
    if (r < f) scrollToRowF(r); else if (r + 1 > f + vis) scrollToRowF(r + 1 - vis);
  };
  const center = o => scrollToRowF(Math.floor(o / W) - (clientH() / RH - 1) / 2);

  /* ---- state ---- */
  let a = -1, b = -1, anchor = -1, cursor = -1, hlk = -1, hovO = -1, curHits = null;
  let hits = null, hitLen = 0, hitIdx = -1;
  const extra = { bookmarks: [] }, hooks = {};
  extra.hook = (n, f) => (hooks[n] ||= []).push(f);
  const call = (n, ...x) => (hooks[n] || []).forEach(f => f(...x)), any = (n, ...x) => (hooks[n] || []).some(f => f(...x));
  const rebuildItems = () => {
    items = fields.map(f => ({ kind: "f", off: f.off, len: f.len, text: f.text, k: f.k, c: f.c, title: `${f.text} (0x${f.off.toString(16)}, ${f.len} B)` }));
    groups.forEach((g, k) => items.push({ kind: "g", off: g.off, len: g.len, text: g.title, k: -1 - k, c: 0, title: `${g.title} (0x${g.off.toString(16)}, ${g.len} B)` }));
    (extra.dyn || []).forEach(f => items.push({ kind: "f", off: f.off, len: f.len, text: f.text, k: f.k, c: f.c, title: `${f.text} (0x${f.off.toString(16)}, ${f.len} B)` }));
    (extra.items || []).forEach(x => items.push(x));
  };

  /* ---- render ---- */
  function runClasses(rs, re) {
    const out = new Uint8Array(re - rs);
    let i = 0;
    while (i < out.length) {
      const v = byteAt(rs + i);
      if (v === 255) { let j = i; while (j < out.length && byteAt(rs + j) === 255) j++; if (j - i >= 4) out.fill(1, i, j); i = j; }
      else if (v >= 32 && v < 127) { let j = i, u; while (j < out.length && (u = byteAt(rs + j)) >= 32 && u < 127) j++; if (j - i >= 4) out.fill(2, i, j); i = j; }
      else i++;
    }
    return out;
  }
  function render() {
    raf = 0;
    if (!V.alive(token) || !scroller.isConnected) return;
    const ch = clientH(); if (!ch) return;
    const f = firstF(), r0 = Math.floor(f), nr = Math.ceil(ch / RH) + 1;
    const start = r0 * W, end = Math.min(total, (r0 + nr) * W);
    ensure(start, end);
    const rs = Math.max(0, start - 64), re = Math.min(total, end + 64);
    const runs = prefs.runs ? runClasses(rs, re) : null;
    const fm = new Int16Array(Math.max(0, end - start)).fill(-1), gm = new Int16Array(fm.length).fill(-1), mk = new Uint8Array(fm.length);
    for (const fd of allF()) if (fd.off < end && fd.off + fd.len > start) for (let o = Math.max(fd.off, start); o < Math.min(fd.off + fd.len, end); o++) fm[o - start] = fd.k;
    groups.forEach((g, k) => { for (let o = Math.max(g.off, start); o < Math.min(g.off + g.len, end); o++) gm[o - start] = k; });
    if (hits) {
      let lo = 0, hi = hits.length;
      while (lo < hi) { const mid = (lo + hi) >> 1; if (hits[mid] + hitLen <= start) lo = mid + 1; else hi = mid; }
      for (let q = lo; q < hits.length && hits[q] < end; q++) for (let o = Math.max(hits[q], start); o < Math.min(hits[q] + hitLen, end); o++) mk[o - start] = q === hitIdx ? 2 : 1;
    }
    const bm = new Set((extra.bookmarks || []).map(x => Math.floor(x.o / W)));
    let html = "";
    for (let r = r0; r < r0 + nr && r * W < total; r++) {
      const base = r * W, rc = extra.rowClass ? extra.rowClass(r) : "";
      html += `<div class="hr${rc}" style="top:${(r - r0) * RH}px"><b class="ho${bm.has(r) ? " bm" : ""}" data-r="${r}">${H2[(base >>> 24) & 255]}${H2[(base >>> 16) & 255]}${H2[(base >>> 8) & 255]}${H2[base & 255]}</b>`;
      let ah = "";
      for (let c = 0; c < W; c++) {
        const o = base + c; if (o >= total) break;
        const v = byteAt(o), j = o - start;
        let cls = (v === 0 ? " z" : "") + (c > 0 && c % G === 0 ? " gp" : "");
        const fk = fm[j];
        if (fk >= 0) cls += " f" + fOf(fk).c + (fk === hlk ? " hl" : "");
        else if (runs && runs[o - rs]) cls += runs[o - rs] === 1 ? " rf" : " rt";
        const gk = gm[j];
        if (gk >= 0) cls += " g" + (gk & 1) + (groups[gk].off === o ? " gs" : "");
        if (extra.rec && o >= extra.rec[0] && o < extra.rec[1]) cls += o === extra.rec[0] ? " rc rs" : " rc";
        if (o >= a && o < b) cls += " sel";
        if (mk[j]) cls += mk[j] === 2 ? " mc" : " mh";
        if (o === cursor) cls += " cur";
        html += `<span class="hb${cls}" data-o="${o}">${v < 0 ? "··" : H2[v]}</span>`;
        ah += `<span class="ha${cls.replace(" gp", "")}${c === 0 ? " a0" : ""}" data-o="${o}">${v < 0 ? " " : escHtml(v >= 32 && v < 127 ? v : 46)}</span>`;
      }
      html += ah + "</div>";
    }
    rowsEl.innerHTML = html;
    rowsEl.style.transform = `translateY(${-Math.round((f - r0) * RH)}px)`;
    drawMargin(f, r0, nr);
    call("render", f, r0, nr);
    if (hovO >= 0) hoverText(hovO);
    stateTimer();
  }
  const rowY = (r, f) => (r - f) * RH;
  function drawMargin(f, r0, nr) {
    margEl.textContent = "";
    if (!margOn) return;
    const frag = document.createDocumentFragment();
    const lines = new Map();
    for (const p of placed) {
      const it = p.it, r1 = Math.floor((it.off + Math.max(it.len, 1) - 1) / W);
      const inSlot = p.slot >= r0 - 1 && p.slot <= r0 + nr, inSpan = p.row <= r0 + nr && r1 >= r0 - 1;
      if (!inSlot && !inSpan) continue;
      const col = `var(--f${(it.c % 6) + 1})`;
      if (it.kind === "f" && r1 > p.row && inSpan) frag.append(h("div", { class: "mb", style: `left:${dumpW + 4}px;top:${rowY(p.row, f) + 2}px;height:${(r1 - p.row + 1) * RH - 4}px;background:${col}` }));
      if (it.kind === "f" && inSlot) {
        const y = rowY(p.row, f) + 5 + (p.k % 4) * 3;
        frag.append(h("div", { class: "ml", style: `left:${dumpW + 2}px;width:${margX - dumpW - 7}px;top:${y}px;background:${col}` }));
        if (p.slot !== p.row) frag.append(h("div", { class: "ml v", style: `left:${margX - 6}px;top:${y}px;height:${rowY(p.slot, f) + RH / 2 - y}px;background:${col}` }));
      }
    }
    for (const [slot, ps] of bySlot) {
      if (slot < r0 - 1 || slot > r0 + nr) continue;
      const line = h("div", { class: "ms", style: `left:${margX}px;top:${rowY(slot, f)}px;width:${margW}px` });
      for (const p of ps) {
        const it = p.it;
        const chip = h("div", { class: "ma" + (it.kind === "g" ? " gt" : "") + (it.k === hlk && it.kind === "f" ? " hl" : "") + (it.kind === "s" ? " st" : ""), title: it.title, "data-k": it.k, style: `--fc:var(--f${(it.c % 6) + 1})`, text: it.text });
        chip.addEventListener("pointerdown", e => { e.preventDefault(); scroller.focus({ preventScroll: true }); selectRange(it.off, it.off + Math.max(it.len, 1) - 1); });
        chip.addEventListener("pointerenter", () => { if (it.kind === "f" && hlk !== it.k) { hlk = it.k; schedule(); } });
        line.append(chip);
      }
      frag.append(line);
    }
    margEl.append(frag);
  }

  /* ---- hover ---- */
  const fieldAt = o => { const all = allF(); for (let k = all.length - 1; k >= 0; k--) if (o >= all[k].off && o < all[k].off + all[k].len) return all[k]; return null; };
  const groupIdx = o => groups.findIndex(g => o >= g.off && o < g.off + g.len);
  function hoverText(o) {
    const fd = fieldAt(o), v = byteAt(o), g = groupIdx(o);
    tip.textContent = `0x${hex(o)} · ${o}` + (v >= 0 ? ` · 0x${H2[v]} = ${v}` : "") + (fd ? `\n${fd.text}` : "") + (extra.tipExtra ? extra.tipExtra(o) : "") + (g >= 0 ? `\n${groups[g].title}` : "");
  }
  scroller.addEventListener("pointermove", e => {
    const t = e.target.closest?.("[data-o]");
    if (!t) { hovO = -1; tip.classList.remove("show"); if (hlk >= 0 && !e.target.closest(".ma")) { hlk = -1; schedule(); } return; }
    const o = +t.dataset.o;
    if (o !== hovO) {
      document.querySelectorAll(".hv").forEach(x => x.classList.remove("hv"));
      rowsEl.querySelectorAll(`[data-o="${o}"]`).forEach(x => x.classList.add("hv"));
      hovO = o; hoverText(o);
      const fd = fieldAt(o), k = fd ? fd.k : -1;
      if (k !== hlk) { hlk = k; schedule(); }
    }
    tip.classList.add("show");
    const tw = tip.offsetWidth, th = tip.offsetHeight;
    tip.style.left = clamp(e.clientX + 14, 4, innerWidth - tw - 4) + "px";
    tip.style.top = (e.clientY + 18 + th > innerHeight ? e.clientY - th - 10 : e.clientY + 18) + "px";
  });
  scroller.addEventListener("pointerleave", () => { hovO = -1; tip.classList.remove("show"); document.querySelectorAll(".hv").forEach(x => x.classList.remove("hv")); if (hlk >= 0) { hlk = -1; schedule(); } });

  /* ---- selection ---- */
  let pushTimer = 0;
  function stateTimer() {
    clearTimeout(pushTimer);
    pushTimer = setTimeout(() => {
      if (!V.alive(token)) return;
      const patch = { sel: a >= 0 ? `${a}-${b}` : "", off: Math.floor(firstF()) * W, w: prefs.w || "" };
      call("hash", patch);
      Object.assign(V.S, patch);
      history.replaceState(null, "", V.href(Object.assign({ ark: m.ark, i: m.i, tab: "hex" }, patch)));
    }, 150);
  }
  function select(anc, cur, scroll = true) {
    anchor = anc; cursor = cur; a = Math.min(anc, cur); b = Math.max(anc, cur) + 1;
    if (scroll) ensureVisible(cur);
    schedule(); paintInspector(); call("select");
  }
  const selectRange = (x, y, c = true) => { select(x, y); if (c) center(x); };
  const clearSel = () => { a = b = anchor = cursor = -1; schedule(); paintInspector(); call("select"); };

  /* ---- inspector ---- */
  const CELLS = [["off", "Offset"], ["len", "Size"], ["u8", "u8"], ["u16", "u16"], ["u32", "u32"], ["u64", "u64"], ["f32", "f32"], ["f64", "f64"], ["chr", "ASCII"], ["u16s", "UTF-16"], ["rgba", "RGBA"], ["time", "time"], ["i8", "i8"], ["i16", "i16"], ["i32", "i32"], ["i64", "i64"]];
  const cellEls = {};
  for (const [k, label] of CELLS) {
    const val = h("span", { class: "val" });
    cellEls[k] = val;
    inspGrid.append(h("button", { class: "sc", title: "Click to copy", onclick: () => { if (val.dataset.full) V.copy(val.dataset.full); } }, h("small", { text: label }), val));
  }
  let inspSeq = 0;
  async function paintInspector() {
    inspAct.textContent = "";
    const my = ++inspSeq;
    const setC = (k, v, full) => { cellEls[k].textContent = v; cellEls[k].dataset.full = full ?? (v === "–" ? "" : v); cellEls[k].title = full ?? v; };
    if (a < 0) {
      for (const [k] of CELLS) setC(k, "–", "");
      inspField.textContent = "Click a byte or drag for a range; Shift extends; Tab to the dump for the keyboard (Ctrl+C copies, Esc clears).";
      return;
    }
    const n = b - a, bytes = await readSmall(a, 64);
    if (my !== inspSeq || !V.alive(token)) return;
    const le = !prefs.be, dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.length), L = bytes.length;
    const rd = (min, fn) => L >= min ? String(fn()) : "–";
    setC("off", `0x${a.toString(16)} · ${a}`, `0x${hex(a, 8)} · ${a}`); setC("len", n === 1 ? "1 B" : `${n} B · 0x${n.toString(16)}`);
    setC("u8", rd(1, () => dv.getUint8(0))); setC("i8", rd(1, () => dv.getInt8(0)));
    setC("u16", rd(2, () => dv.getUint16(0, le))); setC("i16", rd(2, () => dv.getInt16(0, le)));
    setC("u32", rd(4, () => dv.getUint32(0, le)), rd(4, () => `${dv.getUint32(0, le)} (0x${hex(dv.getUint32(0, le))})`)); setC("i32", rd(4, () => dv.getInt32(0, le)));
    setC("u64", rd(8, () => dv.getBigUint64(0, le)), rd(8, () => `${dv.getBigUint64(0, le)} (0x${dv.getBigUint64(0, le).toString(16)})`)); setC("i64", rd(8, () => dv.getBigInt64(0, le)));
    setC("f32", rd(4, () => f32s(dv.getFloat32(0, le))), rd(4, () => dv.getFloat32(0, le))); setC("f64", rd(8, () => f32s(dv.getFloat64(0, le))), rd(8, () => dv.getFloat64(0, le)));
    const nn = Math.min(n, 24), tx = Array.from(bytes.subarray(0, nn), asc).join("");
    setC("chr", tx + (n > 24 ? "…" : ""), Array.from(bytes.subarray(0, Math.min(n, 64)), asc).join(""));
    let u16 = ""; for (let i = 0; i + 1 < Math.min(L, n, 24); i += 2) { const c = dv.getUint16(i, le); u16 += c >= 32 && c < 0xD800 ? String.fromCharCode(c) : "·"; }
    setC("u16s", u16 || "–", u16 || "");
    if (L >= 4) {
      const [r, g, bl, al] = bytes, hx = "#" + H2[r] + H2[g] + H2[bl] + H2[al];
      setC("rgba", hx, hx);
      cellEls.rgba.prepend(h("i", { class: "swatch checker", style: `background:linear-gradient(rgba(${r},${g},${bl},${al / 255}),rgba(${r},${g},${bl},${al / 255})), conic-gradient(var(--check2) 25%, var(--check1) 0 50%, var(--check2) 0 75%, var(--check1) 0) 0 0 / 8px 8px` }));
    } else setC("rgba", "–", "");
    let time = "–";
    if (L >= 4) { const u = dv.getUint32(0, le); if (u >= 946684800 && u < 2208988800) time = new Date(u * 1000).toISOString().replace(".000Z", "Z") + " (unix)"; }
    if (time === "–" && L >= 8) { const ft = Number(dv.getBigUint64(0, le) / 10000000n) - 11644473600; if (ft >= 788918400 && ft < 2208988800) time = new Date(ft * 1000).toISOString().replace(".000Z", "Z") + " (FILETIME)"; }
    setC("time", time.length > 26 ? time.slice(0, 20) + "…" : time, time === "–" ? "" : time);
    const fd = fieldAt(a);
    inspField.textContent = fd ? `${fd.text} · 0x${fd.off.toString(16)}, ${fd.len} B` : (extra.fieldText?.(a) || "");
    inspAct.append(
      h("button", { class: "btn", title: "Copy the selection as hex (Ctrl+C)", onclick: () => copySel("hex") }, "Copy"),
      h("button", { class: "btn", title: "Other copy formats", "aria-haspopup": "menu", onclick: e => openMenu(e.currentTarget.getBoundingClientRect().left, e.currentTarget.getBoundingClientRect().top, copyItems(), true) }, "Copy as ▾"));
  }

  /* ---- copy ---- */
  const FORMATS = [["hex", "Hex, spaced", "Ctrl+C"], ["hexc", "Hex, compact"], ["c", "C array"], ["rust", "Rust array"], ["b64", "Base64"], ["ascii", "ASCII text", "Ctrl+Shift+C"]];
  /* recognised fields inside [a, b] cut the selection into commented segments; gaps stay uncommented */
  function segments(from, to) {
    const fs = allF().filter(f => f.off <= to && f.off + f.len > from && f.len > 0).sort((x, y) => x.off - y.off || y.len - x.len);
    const out = []; let at = from;
    for (const f of fs) {
      const s = Math.max(f.off, at), e = Math.min(f.off + f.len, to + 1);
      if (e <= s) continue;
      if (s > at) out.push({ s: at, e: s });
      out.push({ s, e, text: (f.text || f.label).replace(/\s+/g, " ") + (e - s < f.len ? " (partial)" : "") });
      at = e;
    }
    if (at <= to) out.push({ s: at, e: to + 1 });
    return out.some(g => g.text) ? out : null;
  }
  function format(bytes, kind, label, segs, base) {
    const hx = Array.from(bytes, v => "0x" + H2[v]);
    const wrap = (pre, post) => pre + "\n" + Array.from({ length: Math.ceil(hx.length / 12) }, (_, i) => "  " + hx.slice(i * 12, i * 12 + 12).join(", ")).join(",\n") + "\n" + post;
    const wrapC = (pre, post) => pre + "\n" + segs.flatMap(g => {
      const rows = []; for (let i = g.s - base; i < g.e - base; i += 12) rows.push("  " + hx.slice(i, Math.min(i + 12, g.e - base)).join(", ") + ",");
      if (g.text) rows[0] += " // " + g.text + ` @0x${g.s.toString(16)}`;
      return rows;
    }).join("\n") + "\n" + post;
    const arr = (pre, post) => segs ? wrapC(pre, post) : wrap(pre, post);
    switch (kind) {
      case "hex": return Array.from(bytes, v => H2[v]).join(" ");
      case "hexc": return Array.from(bytes, v => H2[v]).join("");
      case "c": return arr(`unsigned char ${label}[${bytes.length}] = {`, "};");
      case "rust": return arr(`const ${label.toUpperCase()}: [u8; ${bytes.length}] = [`, "];");
      case "b64": { let s = ""; for (let i = 0; i < bytes.length; i += 8192) s += String.fromCharCode(...bytes.subarray(i, i + 8192)); return btoa(s); }
      default: return Array.from(bytes, asc).join("");
    }
  }
  async function copySel(kind) {
    if (a < 0) { V.toast("Nothing selected"); return; }
    if (b - a > MAXCOPY) { V.toast("Selection over 4 MiB: narrow it first"); return; }
    V.copy(format(await readRange(a, b), kind, `data_${a.toString(16)}`, kind === "c" || kind === "rust" ? segments(a, b) : null, a));
  }
  const copyItems = () => [...FORMATS.map(([k, label, hint]) => ({ label, hint, run: () => copySel(k) })), "-",
    { label: "Offset (hex)", run: () => V.copy("0x" + hex(a)), dis: a < 0 }, { label: "Link to this selection", run: () => { stateTimer(); setTimeout(() => V.copy(location.href), 200); } }];

  /* ---- menu ---- */
  let menuEl = null;
  const closeMenu = () => { if (menuEl) { menuEl.remove(); menuEl = null; document.removeEventListener("pointerdown", outside, true); } };
  const outside = e => { if (menuEl && !menuEl.contains(e.target)) closeMenu(); };
  function openMenu(x, y, list, above = false) {
    closeMenu();
    menuEl = h("div", { class: "hexmenu", role: "menu" }, list.map(it => it === "-" ? h("hr") : h("button", { class: "mi", role: "menuitem", disabled: it.dis, onclick: () => { closeMenu(); it.run(); } }, h("span", { text: it.label }), it.hint ? h("kbd", { text: it.hint }) : null)));
    menuEl.addEventListener("keydown", e => {
      const bs = [...menuEl.querySelectorAll("button:not([disabled])")], k = bs.indexOf(document.activeElement);
      if (e.key === "Escape") { e.stopPropagation(); closeMenu(); scroller.focus(); } else if (e.key === "ArrowDown") { e.preventDefault(); bs[(k + 1) % bs.length].focus(); } else if (e.key === "ArrowUp") { e.preventDefault(); bs[(k + bs.length - 1) % bs.length].focus(); }
    });
    document.body.append(menuEl);
    const r = menuEl.getBoundingClientRect();
    menuEl.style.left = clamp(x, 4, innerWidth - r.width - 4) + "px";
    menuEl.style.top = clamp(above ? y - r.height - 4 : y, 4, innerHeight - r.height - 4) + "px";
    menuEl.querySelector("button:not([disabled])")?.focus();
    document.addEventListener("pointerdown", outside, true);
  }

  /* ---- pointer selection ---- */
  const hexX = c => cw * (10 + 3 * c + (c > 0 ? gapsFor(c + 1, G) : 0));
  function byteFromPoint(x, y) {
    const r = scroller.getBoundingClientRect();
    const row = Math.floor(firstF() + (clamp(y, r.top + 1, r.bottom - 2) - r.top) / RH);
    const xx = x - r.left + scroller.scrollLeft;
    let col = 0;
    const ascX = cw * (10 + 3 * W + gapsFor(W, G) + 1.5);
    if (xx >= ascX) col = clamp(Math.floor((xx - ascX) / cw), 0, W - 1);
    else for (let c = 0; c < W; c++) if (xx >= hexX(c)) col = c;
    return clamp(row * W + col, 0, total - 1);
  }
  let drag = null;
  scroller.addEventListener("pointerdown", e => {
    if (e.button !== 0) return;
    const t = e.target.closest("[data-o],[data-r]"); if (!t) return;
    scroller.focus({ preventScroll: true });
    if (t.dataset.r != null) { const r0 = +t.dataset.r * W; select(r0, Math.min(total - 1, r0 + W - 1), false); return; }
    const o = +t.dataset.o;
    if (e.shiftKey && anchor >= 0) select(anchor, o, false); else { select(o, o, false); drag = { x: e.clientX, y: e.clientY }; }
    e.preventDefault();
  });
  scroller.addEventListener("dblclick", e => { const t = e.target.closest("[data-o]"); const fd = t && fieldAt(+t.dataset.o); if (fd) select(fd.off, fd.off + fd.len - 1, false); });
  const onMove = e => { if (drag) { drag.x = e.clientX; drag.y = e.clientY; dragStep(); } };
  const dragStep = () => {
    const o = byteFromPoint(drag.x, drag.y);
    if (o !== cursor) select(anchor, o, false);
  };
  const dragTick = setInterval(() => {
    if (!drag) return;
    const r = scroller.getBoundingClientRect(), d = drag.y < r.top + 14 ? drag.y - r.top - 14 : drag.y > r.bottom - 14 ? drag.y - r.bottom + 14 : 0;
    if (d) { scrollToRowF(firstF() + clamp(d / 8, -30, 30)); dragStep(); }
  }, 40);
  const onUp = () => { drag = null; };
  window.addEventListener("pointermove", onMove); window.addEventListener("pointerup", onUp);
  scroller.addEventListener("contextmenu", e => {
    const t = e.target.closest("[data-o]"); if (!t) return;
    e.preventDefault();
    const o = +t.dataset.o;
    if (a < 0 || o < a || o >= b) select(o, o, false);
    const fd = fieldAt(o);
    openMenu(e.clientX, e.clientY, [...copyItems(), "-", ...(fd ? [{ label: `Select field “${fd.label}”`, run: () => select(fd.off, fd.off + fd.len - 1, false) }] : []), ...(extra.menuItems?.() || [])]);
  });

  /* ---- keyboard ---- */
  const move = (to, extend) => {
    to = clamp(to, 0, total - 1);
    if (extend) { if (anchor < 0) anchor = to; select(anchor, to); } else select(to, to);
  };
  scroller.addEventListener("keydown", e => {
    if (e.altKey || e.metaKey) return;
    const k = e.key;
    if ((e.ctrlKey) && (k === "c" || k === "C")) { e.preventDefault(); e.stopPropagation(); copySel(e.shiftKey ? "ascii" : "hex"); return; }
    if (e.ctrlKey && (k === "a" || k === "A")) { e.preventDefault(); select(0, total - 1, false); return; }
    if ((k === "Escape" || k === "Enter") && a >= 0) { e.preventDefault(); e.stopPropagation(); clearSel(); return; }
    if (any("key", e)) return;
    const c = cursor >= 0 ? cursor : a >= 0 ? a : Math.floor(firstF()) * W, page = Math.max(1, Math.floor(clientH() / RH) - 1) * W;
    let to = null;
    if (k === "ArrowLeft") to = c - 1; else if (k === "ArrowRight") to = c + 1; else if (k === "ArrowUp") to = c - W; else if (k === "ArrowDown") to = c + W;
    else if (k === "PageUp") to = c - page; else if (k === "PageDown") to = c + page;
    else if (k === "Home") to = e.ctrlKey ? 0 : c - (c % W); else if (k === "End") to = e.ctrlKey ? total - 1 : c - (c % W) + W - 1;
    if (to == null) return;
    e.preventDefault(); e.stopPropagation();
    if (a < 0 && !e.shiftKey && ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].includes(k)) to = c;
    move(to, e.shiftKey);
  });
  scroller.addEventListener("scroll", () => schedule());

  /* ---- go to ---- */
  const goInput = h("input", { type: "text", id: "goto", size: "14", placeholder: "go to: 0x…, 123, +16, field", list: "hexgo", "aria-label": "Go to offset, relative offset or field name", autocomplete: "off", spellcheck: "false" });
  const goList = h("datalist", { id: "hexgo" }, [...new Set(fields.map(f => f.label))].slice(0, 300).map(l => h("option", { value: l })));
  const parseNum = s => /^0x[0-9a-f]+$/i.test(s) ? parseInt(s, 16) : /^[0-9]+$/.test(s) ? parseInt(s, 10) : /^[0-9a-f]+$/i.test(s) ? parseInt(s, 16) : NaN;
  function jump() {
    const v = goInput.value.trim(); if (!v) return;
    goInput.classList.remove("bad");
    let n = NaN, len = 1;
    const rel = /^([+-])\s*(.+)$/.exec(v);
    if (rel && Number.isFinite(parseNum(rel[2]))) n = (cursor >= 0 ? cursor : a >= 0 ? a : Math.floor(firstF()) * W) + (rel[1] === "-" ? -1 : 1) * parseNum(rel[2]);
    else if (Number.isFinite(parseNum(v))) n = parseNum(v);
    else {
      const q = v.toLowerCase();
      const fd = fields.find(f => f.label.toLowerCase() === q) || fields.find(f => f.label.toLowerCase().includes(q));
      const bk = extra.findName?.(q);
      if (fd) { n = fd.off; len = fd.len; } else if (bk) { n = bk.o; len = bk.len || 1; }
    }
    if (!Number.isFinite(n) || n < 0 || n >= total) { goInput.classList.add("bad"); V.toast(Number.isFinite(n) ? "Offset out of range" : "No offset, field or bookmark matches"); return; }
    select(n, Math.min(total - 1, n + len - 1), false); center(n);
  }
  goInput.addEventListener("keydown", e => { if (e.key === "Enter") jump(); else if (e.key === "Escape") { goInput.blur(); scroller.focus(); } e.stopPropagation(); });
  goInput.addEventListener("input", () => goInput.classList.remove("bad"));

  /* ---- toolbar ---- */
  const sel = (label, id, opts, val, cb) => h("label", { class: "tsel" }, h("span", { class: "muted", text: label }), h("select", { id, "aria-label": label, onchange: e => cb(e.target.value) }, opts.map(([v, t]) => h("option", { value: v, selected: String(v) === String(val) ? true : null, text: t }))));
  const sw = (label, on, cb, title) => { const bt = h("button", { class: "sw", role: "switch", "aria-checked": String(on), title, onclick: () => { const v = bt.getAttribute("aria-checked") !== "true"; bt.setAttribute("aria-checked", String(v)); cb(v); } }, h("i"), label); return bt; };
  const relayout = () => { layout(true); schedule(); stateTimer(); };
  const seg = h("span", { class: "seg", role: "group", "aria-label": "Byte order of the inspector" }, ...[["LE", false], ["BE", true]].map(([t, be]) =>
    h("button", { class: "btn" + (prefs.be === be ? " on" : ""), "aria-pressed": String(prefs.be === be), title: be ? "Big-endian" : "Little-endian", onclick: e => { prefs.be = be; savePrefs(); seg.querySelectorAll("button").forEach(x => { const on = x === e.currentTarget; x.classList.toggle("on", on); x.setAttribute("aria-pressed", String(on)); }); paintInspector(); } }, t)));
  extra.tool = tool;
  tool.append(goInput, goList, h("button", { class: "btn", onclick: jump }, "Go"),
    sel("Bytes/row", "hexw", [[0, "Auto"], [8, "8"], [16, "16"], [32, "32"]], prefs.w, v => { prefs.w = +v; savePrefs(); relayout(); }),
    sel("Group", "hexg", [[4, "4"], [8, "8"]], prefs.g, v => { prefs.g = +v; savePrefs(); relayout(); }),
    seg,
    sw("Runs", prefs.runs, v => { prefs.runs = v; savePrefs(); schedule(); }, "Tint runs of 0xFF and printable text of 4 bytes or more"),
    sw("Labels", prefs.marg, v => { prefs.marg = v; savePrefs(); relayout(); }, "Field labels in the margin (hidden when there is no room)"));

  /* ---- start ---- */
  const cleanups = [];
  V.cleanup = () => {
    clearInterval(dragTick); clearTimeout(pushTimer); cancelAnimationFrame(raf); closeMenu(); tip.remove();
    window.removeEventListener("pointermove", onMove); window.removeEventListener("pointerup", onUp); ro.disconnect(); cleanups.forEach(f => f());
  };
  const ro = new ResizeObserver(() => { if (V.alive(token)) { layout(true); schedule(); } });
  ro.observe(scroller);
  extra.api = { call, any, scroller, tool, body, panel, token, total, avail, m, fields, groups, prefs, savePrefs, get W() { return W; }, get rows() { return rows; }, firstF, scrollToRowF, center, ensureVisible, select, selectRange, clearSel, schedule, readRange, readSmall, byteAt, relayout, rebuildItems, place, openMenu, closeMenu, jump, goInput, copySel, paintInspector, cleanups, stateTimer, get sel() { return [a, b, anchor, cursor]; }, setHits(x, len, idx) { hits = x; hitLen = len; hitIdx = idx; schedule(); }, hex, h, store, cw: () => cw, dumpW: () => dumpW, margOn: () => margOn };
  const stepGroup = d => {
    if (!groups.length) return false;
    const cur = a >= 0 ? groups.findIndex(g => a >= g.off && a < g.off + g.len) : -1;
    const k = clamp((cur < 0 ? (d > 0 ? -1 : groups.length) : cur) + d, 0, groups.length - 1);
    select(groups[k].off, groups[k].off + 3, false); center(groups[k].off);
    return true;
  };
  V.hexKey = e => {
    if (e.ctrlKey || e.metaKey || e.altKey) return false;
    if (any("hexKey", e)) return true;
    if (e.key === "n" || e.key === "p") return stepGroup(e.key === "n" ? 1 : -1);
    if (e.key === "g") { goInput.focus(); goInput.select(); return true; }
    return false;
  };
  (V.hexExtras || []).forEach(f => f(extra));
  rebuildItems();
  layout(false);
  const sl = S.sel ? S.sel.split("-").map(Number) : null;
  if (sl && Number.isFinite(sl[0]) && sl[0] < total) { select(sl[0], Math.min(total - 1, Math.max(sl[1] - 1, sl[0])), false); center(sl[0]); } else paintInspector();
  render();
  await loadChunk(Math.floor(firstF() * W / CHUNK));
  if (V.alive(token)) schedule();
  call("start");
};
})();
