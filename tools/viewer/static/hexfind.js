"use strict";
/* Hex view: search in the whole decoded entry (hex with wildcards, ASCII, UTF-16LE, u16, u32, f32), all occurrences highlighted. */
(V.hexExtras = V.hexExtras || []).push(extra => {
  const A = extra.api, { h, total } = Object.assign({ h: V.h }, A);
  const MODES = [["hex", "Hex"], ["ascii", "ASCII"], ["utf16", "UTF-16LE"], ["u16", "u16"], ["u32", "u32"], ["f32", "f32"]];
  const HIT_CAP = 200000, SEG = 1 << 20;
  const ph = { hex: "53 ?? 45 54  (?? any byte)", ascii: "text", utf16: "text (2 bytes per character)", u16: "number, 0x… or decimal", u32: "number, 0x… or decimal", f32: "float, e.g. 1.5" };
  let mode = "hex", seq = 0, hits = null, len = 0, idx = -1, last = "";
  const input = h("input", { type: "text", id: "hfind", size: "18", placeholder: ph.hex, "aria-label": "Find bytes in the whole entry", autocomplete: "off", spellcheck: "false" });
  const msel = h("select", { "aria-label": "Search type", onchange: e => { mode = e.target.value; input.placeholder = ph[mode]; run(); } }, MODES.map(([v, t]) => h("option", { value: v, text: t })));
  const cnt = h("span", { class: "cnt", "aria-live": "polite" });
  const btn = (t, label, d) => h("button", { class: "btn", "aria-label": label, title: label + (d > 0 ? " (Enter, F3)" : " (Shift+Enter, Shift+F3)"), onclick: () => step(d) }, t);
  extra.tool.append(h("span", { class: "hexfind", role: "search" }, input, msel, btn("‹", "Previous match", -1), btn("›", "Next match", 1), cnt));

  function compile(text) {
    const be = A.prefs.be;
    if (mode === "hex") {
      const s = text.replace(/\s+/g, "").replace(/^0x/i, "");
      if (!s || s.length % 2 || !/^[0-9a-f?]+$/i.test(s)) return { error: "hex pairs, ?? for any byte, ?x or x? for a nibble" };
      const n = s.length / 2, bytes = new Uint8Array(n), mask = new Uint8Array(n);
      for (let i = 0; i < n; i++) {
        const [x, y] = [s[2 * i], s[2 * i + 1]];
        bytes[i] = parseInt((x === "?" ? "0" : x) + (y === "?" ? "0" : y), 16);
        mask[i] = (x === "?" ? 0 : 0xf0) | (y === "?" ? 0 : 0x0f);
      }
      return { bytes, mask: mask.every(v => v === 255) ? null : mask };
    }
    if (mode === "ascii") { if (!text) return { error: "empty" }; return /^[\x00-\xff]+$/.test(text) ? { bytes: Uint8Array.from(text, c => c.charCodeAt(0)) } : { error: "Latin-1 characters only" }; }
    if (mode === "utf16") { if (!text) return { error: "empty" }; const b = new Uint8Array(text.length * 2); [...text].forEach((c, i) => { b[2 * i] = c.charCodeAt(0) & 255; b[2 * i + 1] = c.charCodeAt(0) >> 8; }); return { bytes: b }; }
    if (mode === "f32") { const v = parseFloat(text); if (!Number.isFinite(v)) return { error: "not a number" }; const b = new Uint8Array(4); new DataView(b.buffer).setFloat32(0, v, !be); return { bytes: b }; }
    const n = /^0x[0-9a-f]+$/i.test(text) ? parseInt(text, 16) : /^[0-9]+$/.test(text) ? parseInt(text, 10) : NaN, size = mode === "u16" ? 2 : 4;
    if (!Number.isFinite(n) || n >= 2 ** (8 * size)) return { error: `0 to ${2 ** (8 * size) - 1}` };
    const b = new Uint8Array(size); const dv = new DataView(b.buffer); size === 2 ? dv.setUint16(0, n, !be) : dv.setUint32(0, n, !be); return { bytes: b };
  }
  function scan(buf, pat, base, upto, out) {
    const { bytes, mask } = pat, n = bytes.length;
    if (!mask) {
      for (let i = buf.indexOf(bytes[0]); i >= 0 && i < upto; i = buf.indexOf(bytes[0], i + 1)) {
        let k = 1; while (k < n && buf[i + k] === bytes[k]) k++;
        if (k === n) { out.push(base + i); if (out.length >= HIT_CAP) return; }
      }
      return;
    }
    for (let i = 0; i < upto && i + n <= buf.length; i++) {
      let k = 0; while (k < n && (buf[i + k] & mask[k]) === bytes[k]) k++;
      if (k === n) { out.push(base + i); if (out.length >= HIT_CAP) return; }
    }
  }
  async function run() {
    const my = ++seq, text = input.value.trim();
    input.classList.remove("bad"); hits = null; idx = -1; A.setHits(null, 0, -1); cnt.textContent = ""; last = text ? `${mode}:${text}` : "";
    A.stateTimer(); A.call("find");
    if (!text) return;
    const pat = compile(text);
    if (pat.error) { input.classList.add("bad"); cnt.textContent = pat.error; return; }
    len = pat.bytes.length;
    const out = [];
    for (let p = 0; p < A.total; p += SEG) {
      const buf = await A.readRange(p, Math.min(A.total, p + SEG + len - 1));
      if (my !== seq || !V.alive(A.token)) return;
      scan(buf, pat, p, Math.min(SEG, A.total - p), out);
      cnt.textContent = `${out.length}${out.length >= HIT_CAP ? "+" : ""} · ${Math.round(100 * Math.min(1, (p + SEG) / A.total))}%`;
      if (out.length >= HIT_CAP) break;
    }
    hits = Int32Array.from(out);
    const cur = A.sel[3] >= 0 ? A.sel[3] : Math.floor(A.firstF()) * A.W;
    let k = hits.findIndex(x => x >= cur); if (k < 0) k = 0;
    idx = hits.length ? k : -1;
    A.setHits(hits, len, idx); A.call("find");
    if (!hits.length) { input.classList.add("bad"); cnt.textContent = "no match"; return; }
    show();
  }
  function show() {
    cnt.textContent = `${idx + 1} / ${hits.length}${hits.length >= HIT_CAP ? "+" : ""}`;
    A.setHits(hits, len, idx);
    A.select(hits[idx], hits[idx] + len - 1, false); A.center(hits[idx]);
  }
  function step(d) {
    if (!hits || !hits.length) { if (input.value.trim() && !hits) run(); return; }
    idx = (idx + d + hits.length) % hits.length; show();
  }
  let t;
  input.addEventListener("input", () => { clearTimeout(t); t = setTimeout(run, 250); });
  input.addEventListener("keydown", e => {
    if (e.key === "Enter") { e.preventDefault(); clearTimeout(t); if (hits && last === `${mode}:${input.value.trim()}`) step(e.shiftKey ? -1 : 1); else run(); }
    else if (e.key === "Escape") { input.value = ""; run(); input.blur(); A.scroller.focus(); }
    else if (e.key === "F3") { e.preventDefault(); step(e.shiftKey ? -1 : 1); }
    e.stopPropagation();
  });
  extra.hook("key", e => { if (e.key === "F3") { e.preventDefault(); step(e.shiftKey ? -1 : 1); return true; } return false; });
  extra.hook("hexKey", e => { if (e.key === "f") { input.focus(); input.select(); return true; } return false; });
  extra.hook("hash", patch => { patch.hf = last; });
  extra.find = { get hits() { return hits; }, get len() { return len; }, get idx() { return idx; } };
  extra.hook("start", () => {
    const hf = V.S.hf, k = hf ? hf.indexOf(":") : -1;
    if (k > 0 && MODES.some(([v]) => v === hf.slice(0, k))) { mode = hf.slice(0, k); msel.value = mode; input.placeholder = ph[mode]; input.value = hf.slice(k + 1); run(); }
  });
});
