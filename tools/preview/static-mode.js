"use strict";
/* Static-mode adapter: V.api answers from the files written by tools/preview/export_viewer.py instead of serve.py.
   Loaded after previews.js and before boot.js; every URL is relative so the viewer can live under any path. */
(() => {
  const { h, fmtSize } = V;
  const url = (cat, ark, name) => `${cat}/${ark.split("/").map(encodeURIComponent).join("/")}/${name}`;
  const fail = m => { throw new Error(m); };

  const jc = new Map();
  const jget = u => {
    if (!jc.has(u)) {
      if (jc.size > 200) jc.delete(jc.keys().next().value);
      jc.set(u, fetch(u).then(r => r.ok ? r.json() : fail(r.status === 404 ? "not part of the static preview" : r.statusText)).catch(e => { jc.delete(u); throw e; }));
    }
    return jc.get(u);
  };
  async function range(u, off, len) {
    const r = await fetch(u, { headers: { Range: `bytes=${off}-${off + len - 1}` } });
    if (r.status === 416) return new ArrayBuffer(0);
    if (!r.ok) fail(r.status === 404 ? "not part of the static preview" : r.statusText);
    const b = await r.arrayBuffer();
    return r.status === 206 ? b : b.slice(off, off + len);
  }
  const b64 = u8 => { let s = ""; for (let i = 0; i < u8.length; i += 0x8000) s += String.fromCharCode.apply(null, u8.subarray(i, i + 0x8000)); return btoa(s); };

  /* ---- listings computed from the per-source column arrays ---- */
  const index = () => jget("d/index.json");
  const cols = ark => jget(`d/rows/${ark.split("/").map(encodeURIComponent).join("/")}.json`);
  const row = (c, i) => ({ i, hash: c.hash[i] || null, name: c.name[i] || null, grade: c.grade[i] || null, kind: c.kinds[c.kind[i]], size: c.real[i], stored: c.stored[i], method: c.flag[i] === 2 ? "file" : c.flag[i] ? "LZSS" : "stored" });
  const sortKey = (c, i) => (c.name[i] || c.hash[i] || "").toLowerCase();

  function dirIndex(c) {
    if (c._dirs) return c._dirs;
    const d = new Map(), get = k => { if (!d.has(k)) d.set(k, [new Map(), []]); return d.get(k); };
    for (let i = 0; i < c.n; i++) {
      const parts = c.name[i] ? c.name[i].split("/") : ["_unnamed", "-"];
      for (let k = 0; k < parts.length - 1; k++) { const e = get(parts.slice(0, k).join("/")); e[0].set(parts[k], (e[0].get(parts[k]) || 0) + 1); }
      get(parts.slice(0, -1).join("/"))[1].push(i);
    }
    return c._dirs = d;
  }
  function typeIndex(c) {
    if (c._types) return c._types;
    const by = {};
    for (let i = 0; i < c.n; i++) (by[c.kinds[c.kind[i]]] ||= []).push(i);
    for (const ids of Object.values(by)) ids.sort((a, b) => (!c.name[a] - !c.name[b]) || (sortKey(c, a) < sortKey(c, b) ? -1 : sortKey(c, a) > sortKey(c, b) ? 1 : a - b));
    return c._types = by;
  }
  function matcher(s) {
    if (s.length > 120) fail("pattern too long (max 120 characters)");
    const m = s.match(/^\/(.+)\/(c?)$/);
    if (m) {
      if (/\([^)]*[+*][^)]*\)\s*[+*{]|\([^)]*\{\d*,\d*\}[^)]*\)\s*[+*{]/.test(m[1])) fail("pattern refused: a quantified group that contains a quantifier can backtrack without bound");
      try { const rx = new RegExp(m[1], m[2] ? "" : "i"); return t => rx.test(t); } catch (e) { fail("invalid regular expression: " + e.message); }
    }
    if (/[*?]/.test(s)) { const rx = new RegExp("^" + s.replace(/[.+^${}()|[\]\\]/g, "\\$&").replace(/\*/g, ".*").replace(/\?/g, ".") + "$", "is"); return t => rx.test(t); }
    const low = s.toLowerCase();
    return t => t.toLowerCase().includes(low);
  }
  async function search(q) {
    const s = (q.q || "").trim(), limit = Math.min(+q.limit || 200, 1000), off = +q.offset || 0, anon = q.anon === "1";
    const match = s ? matcher(s) : null, idx = await index();
    const arks = q.ark ? [q.ark] : idx.archives.map(a => a.id);
    let total = 0; const hits = [];
    for (const ark of arks) {
      const c = await cols(ark), loose = ark === "@install";
      for (let i = 0; i < c.n; i++) {
        const n = c.name[i];
        if (anon && n) continue;
        if (q.kind && c.kinds[c.kind[i]] !== q.kind) continue;
        if (loose && (q.grade || anon)) continue;
        if (!loose && q.grade && (!n || c.grade[i] !== q.grade)) continue;
        if (match && !((n && match(n)) || (c.hash[i] && match(c.hash[i])))) continue;
        total++;
        if (total > off && hits.length < limit) hits.push({ ark, ...row(c, i) });
      }
    }
    return { total, hits };
  }

  /* ---- per-entry files ---- */
  const E = (ark, i) => jget(url("d/e", ark, i + ".json"));
  const part = async (ark, i, key) => { const v = (await E(ark, i))[key]; if (!v) fail("not part of the static preview"); return v.error ? fail(v.error) : v; };
  const rawUrl = (ark, i) => url("r", ark, i + ".bin");

  async function raw(q) {
    const e = (await E(q.ark, q.i)).entry, st = e.static, off = +q.off || 0;
    const len = q.all === "1" ? st.rawlen : Math.min(+q.len || 4096, Math.max(0, st.rawlen - off));
    if (off >= st.rawlen && e.size > 0) fail(`beyond the published excerpt: ${fmtSize(st.rawlen)} of ${fmtSize(e.size)} are available in this static copy`);
    return len ? range(rawUrl(q.ark, q.i), off, len) : new ArrayBuffer(0);
  }
  async function text(q) {
    const e = (await E(q.ark, q.i)).entry, b = new Uint8Array(await range(rawUrl(q.ark, q.i), 0, 512 << 10));
    let t = new TextDecoder("utf-8").decode(b.subarray(b[0] === 0xef && b[1] === 0xbb && b[2] === 0xbf ? 3 : 0));
    if (e.static.rawlen < Math.min(e.size, 512 << 10)) t += `\n\n[excerpt: this static copy publishes only the first ${fmtSize(e.static.rawlen)} of ${fmtSize(e.size)}]`;
    return { text: t, truncated: e.size > b.length };
  }
  async function mesh(q) {
    const m = await jget(url("d/m", q.ark, q.i + ".json"));
    if (m.error) fail(m.error);
    const bb = await (await fetch(url("d/m", q.ark, q.i + ".bin"))).arrayBuffer(), span = m.max.map((v, k) => Math.max(v - m.min[k], 1e-9));
    return { ...m, meshes: m.meshes.map(p => {
      let pos, idx;
      if (m.fmt === "f32") {
        pos = new Float32Array(bb.slice(p.pq[0], p.pq[0] + p.pq[1]));
        idx = new Uint32Array(bb.slice(p.iq[0], p.iq[0] + p.iq[1]));
      } else {
        const pq = new Uint16Array(bb.slice(p.pq[0], p.pq[0] + p.pq[1]));
        pos = new Float32Array(pq.length);
        for (let j = 0; j < pq.length; j++) pos[j] = m.min[j % 3] + pq[j] / 65535 * span[j % 3];
        idx = Uint32Array.from(new Uint16Array(bb.slice(p.iq[0], p.iq[0] + p.iq[1])));
      }
      return { draw: p.draw, material: p.material, verts: p.verts, tris: p.tris, pos: b64(new Uint8Array(pos.buffer)), idx: b64(new Uint8Array(idx.buffer)) };
    }) };
  }
  async function frames(q) {
    const v = await jget(url("d/v", q.ark, q.i + ".json")), fs = v.w * v.h + 2 * (v.w >> 1) * (v.h >> 1), a = +q.start || 0, n = Math.min(+q.count || 1, v.decodable - a);
    return range(url("d/f", q.ark, q.i + ".yuv"), a * fs, n * fs);
  }

  const ROUTES = {
    "/api/archives": async () => (await index()).archives,
    "/api/kinds": async () => (await index()).kinds,
    "/api/refsum": async () => (await index()).refsum,
    "/api/kindarks": async q => (await index()).kindarks[q.kind] || [],
    "/api/map": q => cols(q.ark),
    "/api/types": async q => { const c = await cols(q.ark), d = (await index()).kinddesc; return Object.entries(typeIndex(c)).map(([kind, v]) => ({ kind, count: v.length, desc: d[kind] || "" })).sort((a, b) => b.count - a.count || (a.kind < b.kind ? -1 : 1)); },
    "/api/typelist": async q => {
      const c = await cols(q.ark), ids = typeIndex(c)[q.kind] || [], off = +q.offset || 0; let lim = Math.min(+q.limit || 200, 1000);
      if (q.upto != null && ids.includes(+q.upto)) lim = Math.max(lim, (Math.floor(ids.indexOf(+q.upto) / lim) + 1) * lim - off);
      return { total: ids.length, offset: off, rows: ids.slice(off, off + lim).map(i => row(c, i)) };
    },
    "/api/ls": async q => {
      const c = await cols(q.ark), [subs, files] = dirIndex(c).get(q.dir || "") || [new Map(), []];
      const rows = files.map(i => row(c, i)).sort((a, b) => (!a.name - !b.name) || ((a.name || a.hash || "").toLowerCase() < (b.name || b.hash || "").toLowerCase() ? -1 : (a.name || a.hash || "").toLowerCase() > (b.name || b.hash || "").toLowerCase() ? 1 : 0));
      return { dirs: [...subs].sort((a, b) => a[0] < b[0] ? -1 : 1).map(([name, count]) => ({ name, count })), files: rows.slice(0, 2000), more: Math.max(0, rows.length - 2000) };
    },
    "/api/search": search,
    "/api/entry": async q => (await part(q.ark, q.i, "entry")),
    "/api/sections": q => part(q.ark, q.i, "sections"),
    "/api/refs": q => part(q.ark, q.i, "refs"),
    "/api/tex": q => part(q.ark, q.i, "tex"),
    "/api/lip": q => part(q.ark, q.i, "lip"),
    "/api/text": text,
    "/api/mesh": mesh,
    "/api/audio": q => jget(url("d/a", q.ark, q.i + ".json")).then(a => a.error ? fail(a.error) : a),
    "/api/video": q => jget(url("d/v", q.ark, q.i + ".json")).then(v => v.error ? fail(v.error) : v),
    "/api/sav": () => fail("saves are not part of the static preview"),
  };
  const BINARY = {
    "/api/raw": raw,
    "/api/frames": frames,
    "/api/wav": q => fetch(url("d/w", q.ark, `${q.i}-${q.id}.wav`)).then(r => r.ok ? r.arrayBuffer() : fail("not part of the static preview")),
  };

  V.api = async function (path, params) {
    const q = params || {};
    const f = ROUTES[path] || BINARY[path] || fail("unknown route " + path);
    return f(q);
  };
  V.fetchRange = async (m, off, len) => new Uint8Array(await range(url((await index()).full ? "r" : "t", m.ark, m.i + ".bin"), off, len));

  /* ---- what is cut, said where the person looks ---- */
  let xref;
  const loadXref = () => xref ||= fetch("../xref.json").then(r => r.ok ? r.json() : {}).catch(() => ({}));
  const citedIn = (chips, m) => loadXref().then(x => {
    const docs = (x.path || {})[m.name] || [];
    if (!docs.length || !chips.isConnected || V.meta !== m) return;
    chips.append(h("span", { class: "chip", text: "cited in" }), ...docs.slice(0, 6).map(d => h("a", {
      class: "chip", href: "../docs/#/" + d.doc.replace(/\.md$/, ""), target: "_self", title: d.title,
      text: d.title.replace(/`/g, "").slice(0, 44),
    })), docs.length > 6 ? h("span", { class: "chip", text: `+${docs.length - 6}` }) : null);
  });
  V.chipHook = (chips, m) => {
    citedIn(chips, m);
    const s = m.static, chip = (text, title) => chips.append(h("span", { class: "chip", text, title }));
    if (!s) return;
    if (s.rawlen < m.size) chip(`excerpt ${fmtSize(s.rawlen)}`, `This static copy publishes only the first ${fmtSize(s.rawlen)} of the ${fmtSize(m.size)} of this entry (hex and info stop there).`);
    for (const n of s.notes || []) chip(/^Not published/.test(n) ? "not published" : "degraded", n);
    if (s.tex_max) chip(`textures reduced to ${s.tex_max}px` + (s.tex_omitted ? `, ${s.tex_omitted} image${s.tex_omitted > 1 ? "s" : ""} left out` : ""), "Mips above the limit are dropped (or the image is averaged down); the pixel data shown is not the original resolution.");
  };
  document.addEventListener("click", async e => {
    const a = e.target.closest?.('a[href^="/api/raw"]');
    if (!a) return;
    e.preventDefault();
    const q = Object.fromEntries(new URL(a.href, location.href).searchParams), s = (await E(q.ark, q.i)).entry;
    if (s.static.rawlen < s.size) return V.toast(`Only the first ${fmtSize(s.static.rawlen)} of this entry are published in the static copy`);
    h("a", { href: rawUrl(q.ark, q.i), download: a.download }).click();
  }, true);
  index().then(ix => document.querySelector("#welcome p")?.after(h("p", { class: "muted", text: ix.full
    ? "Full static copy: bytes, textures, models (float32) and sounds are the originals. Only video frames are re-sampled for the browser (the Bink file itself is complete). A \"degraded\" chip marks any entry that is not original."
    : "Static copy for review. Small types are complete; large ones keep an excerpt of their bytes, textures are reduced, models simplified, sounds and videos are short excerpts. A chip on each entry says what is cut." })));
})();
