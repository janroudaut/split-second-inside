"use strict";
/* docsify plugin: interactive blocks. <div data-widget="hash"></div>, <div data-widget="lzss" data-text="..."></div> */
(() => {
  const el = (tag, attrs, ...kids) => { const e = Object.assign(document.createElement(tag), attrs || {}); e.append(...kids.filter(k => k != null)); return e; };
  const hex = (n, w = 2) => n.toString(16).padStart(w, "0");
  const VIEWER = new URL("../viewer-full/", location.href.replace(/#.*/, "")).href;

  /* ---- path hash: h = h * 31 + c (u32), the key of an .ark entry (docs/02, docs/03) ---------------------------------- */
  const hashWidget = root => {
    const input = el("input", { type: "text", value: "environments/levels/downtown/downtown.static.ark", spellcheck: false, "aria-label": "Path to hash" });
    const out = el("div", { className: "wg-out" });
    const steps = el("div", { className: "wg-steps" });
    const run = () => {
      const p = input.value.replace(/\\/g, "/").toLowerCase();
      let h = 0, rows = [];
      for (const c of new TextEncoder().encode(p)) { const n = (Math.imul(h, 31) + c) >>> 0; rows.push([String.fromCharCode(c), c, h, n]); h = n; }
      out.replaceChildren(el("span", { className: "wg-big", textContent: "0x" + hex(h, 8) }), el("span", { className: "wg-dim", textContent: ` = ${h.toLocaleString("en")}   (${rows.length} bytes, lower-cased, "/" separators)` }), " ",
        el("a", { href: VIEWER + "#q=" + hex(h, 8), target: "_self", textContent: "look it up in the viewer ↗" }));
      steps.replaceChildren(el("table", {}, el("thead", {}, el("tr", {}, ...["char", "byte", "h before", "h × 31 + byte (mod 2³²)"].map(t => el("th", { textContent: t })))),
        el("tbody", {}, ...rows.slice(0, 8).map(([ch, c, a, b]) => el("tr", {}, el("td", { textContent: ch }), el("td", { textContent: c }), el("td", { textContent: "0x" + hex(a, 8) }), el("td", { textContent: "0x" + hex(b, 8) }))),
          rows.length > 8 ? el("tr", {}, el("td", { colSpan: 4, className: "wg-dim", textContent: `… ${rows.length - 8} more bytes` })) : null)));
    };
    input.addEventListener("input", run);
    root.append(el("div", { className: "wg-title", textContent: "Hash a path" }), input, out, steps);
    run();
  };

  /* ---- LZSS: encode a text with the game's scheme, then replay the decoder item by item (docs/02) ---------------------- */
  const encode = data => {
    const ring = new Uint8Array(4096); let r = 4078, i = 0;
    const items = [];
    while (i < data.length) {
      let best = { len: 0, pos: 0 };
      const maxl = Math.min(18, data.length - i);
      for (let p = 0; p < 4096; p++) {
        const saved = []; let k = 0;
        for (; k < maxl; k++) {
          if (ring[(p + k) & 4095] !== data[i + k]) break;
          saved.push(ring[(r + k) & 4095]); ring[(r + k) & 4095] = data[i + k];
        }
        for (let j = 0; j < saved.length; j++) ring[(r + j) & 4095] = saved[j];
        if (k > best.len) best = { len: k, pos: p };
      }
      const take = best.len >= 3 ? best.len : 1;
      items.push(best.len >= 3 ? { ref: best.pos, len: best.len } : { lit: data[i] });
      for (let k = 0; k < take; k++) { ring[r] = data[i + k]; r = (r + 1) & 4095; }
      i += take;
    }
    const bytes = [];
    for (let g = 0; g < items.length; g += 8) {
      let flag = 0; const body = [];
      items.slice(g, g + 8).forEach((it, b) => {
        if ("lit" in it) { flag |= 1 << b; body.push(it.lit); } else body.push(it.ref & 255, ((it.ref >> 4) & 0xf0) | (it.len - 3));
      });
      bytes.push(flag, ...body);
    }
    return { items, bytes };
  };

  const lzssWidget = root => {
    const input = el("input", { type: "text", value: root.dataset.text || "abracadabra abracadabra abracadabra", maxLength: 160, spellcheck: false, "aria-label": "Text to compress" });
    const stats = el("div", { className: "wg-dim" }), list = el("div", { className: "wg-items" }), outp = el("div", { className: "wg-text" }), note = el("div", { className: "wg-note" });
    let enc, step = 0, timer = 0;
    const show = () => {
      const text = []; let o = 0;
      list.replaceChildren(...enc.items.map((it, k) => {
        const n = "lit" in it ? 1 : it.len, d = el("span", { className: "wg-item " + ("lit" in it ? "lit" : "ref") + (k === step - 1 ? " cur" : "") + (k >= step ? " todo" : ""), textContent: "lit" in it ? (it.lit === 32 ? "␠" : JSON.stringify(String.fromCharCode(it.lit)).slice(1, -1)) : `⟨${it.ref},${it.len}⟩`, title: "lit" in it ? `literal 0x${hex(it.lit)}` : `copy ${it.len} bytes from ring[${it.ref}]` });
        return d;
      }));
      let acc = "";
      const spans = [];
      enc.items.slice(0, step).forEach(it => {
        if ("lit" in it) { acc += String.fromCharCode(it.lit); spans.push(el("span", { className: "lit", textContent: String.fromCharCode(it.lit) })); }
        else { const s = el("span", { className: "ref", textContent: "" }); spans.push(s); s.dataset.len = it.len; }
      });
      // the decoder's text is the input prefix: reconstruct from the input to keep one source of truth
      const src = [...new TextEncoder().encode(input.value)]; let q = 0;
      outp.replaceChildren(...enc.items.slice(0, step).map(it => { const n = "lit" in it ? 1 : it.len; const s = el("span", { className: "lit" in it ? "lit" : "ref", textContent: new TextDecoder("latin1").decode(Uint8Array.from(src.slice(q, q + n))) }); q += n; return s; }));
      const it = enc.items[step - 1];
      note.textContent = step === 0 ? "Press ▶ to run the decoder one item at a time." : "lit" in it ? `Item ${step}: flag bit 1, one literal byte 0x${hex(it.lit)}, copied to the output and written into the ring.` : `Item ${step}: flag bit 0, two bytes b0=0x${hex(it.ref & 255)} b1=0x${hex(((it.ref >> 4) & 0xf0) | (it.len - 3))}: pos = b0 | (b1 & 0xf0) << 4 = ${it.ref}, len = (b1 & 0x0f) + 3 = ${it.len}; ${it.len} bytes are copied out of ring[${it.ref}…] (ring position 4078 = the first free slot at the start).`;
      btnPrev.disabled = step === 0; btnNext.disabled = step === enc.items.length;
    };
    const build = () => {
      clearInterval(timer); timer = 0;
      const data = [...new TextEncoder().encode(input.value)];
      enc = encode(data); step = 0;
      const refs = enc.items.filter(i => "ref" in i).length;
      stats.textContent = `${data.length} bytes → ${enc.bytes.length} bytes stored (${(100 * enc.bytes.length / Math.max(data.length, 1)).toFixed(0)}%): ${enc.items.length - refs} literals, ${refs} back-references. Stored: ${enc.bytes.slice(0, 24).map(b => hex(b)).join(" ")}${enc.bytes.length > 24 ? " …" : ""}`;
      show();
    };
    const go = d => { step = Math.max(0, Math.min(enc.items.length, step + d)); show(); };
    const btnPrev = el("button", { type: "button", textContent: "◀", title: "Previous item", onclick: () => go(-1) });
    const btnNext = el("button", { type: "button", textContent: "▶", title: "Next item", onclick: () => go(1) });
    const btnPlay = el("button", { type: "button", textContent: "Play", onclick: () => { if (timer) { clearInterval(timer); timer = 0; btnPlay.textContent = "Play"; return; } if (step === enc.items.length) step = 0; btnPlay.textContent = "Pause"; timer = setInterval(() => { if (step >= enc.items.length) { clearInterval(timer); timer = 0; btnPlay.textContent = "Play"; } else go(1); }, 350); } });
    const btnReset = el("button", { type: "button", textContent: "Reset", onclick: () => { step = 0; show(); } });
    input.addEventListener("input", build);
    root.append(el("div", { className: "wg-title", textContent: "Compress a text with the game's LZSS, then decode it item by item" }), input, stats, list, el("div", { className: "wg-ctl" }, btnPrev, btnNext, btnPlay, btnReset), note, outp);
    build();
  };

  /* ---- AI race replay: the racing line and eight cars from a headless race of the sandbox (data from tests/ai_trace.rs) ---------------------------- */
  const raceWidget = async root => {
    const src = new URL(root.dataset.src || "../assets/data/ai-trace-downtown.json", document.baseURI).href;
    root.append(el("div", { className: "wg-title", textContent: "Eight AI cars on a real track: replay of a sandbox race" }));
    let d;
    try { d = await (await fetch(src)).json(); } catch (e) { root.append(el("p", { className: "wg-dim", textContent: "The replay data is not available in this copy." })); return; }
    const NS = "http://www.w3.org/2000/svg", sv = (t, a, ...k) => { const e = document.createElementNS(NS, t); for (const [x, y] of Object.entries(a || {})) e.setAttribute(x, y); e.append(...k); return e; };
    const xs = d.line.flatMap(l => [l[0], l[2]]), zs = d.line.flatMap(l => [l[1], l[3]]);
    const x0 = Math.min(...xs), x1 = Math.max(...xs), z0 = Math.min(...zs), z1 = Math.max(...zs), pad = 24, W = 760, H = Math.round(W * (z1 - z0) / (x1 - x0));
    const sc = (W - 2 * pad) / (x1 - x0), X = x => pad + (x - x0) * sc, Z = z => pad + (z - z0) * sc;
    const G = sv("svg", { viewBox: `0 0 ${W} ${H + 2 * pad}`, role: "img", "aria-label": "Top view of the track with eight cars" });
    G.append(sv("g", { class: "ar-line" }, ...d.line.map(l => sv("line", { x1: X(l[0]), y1: Z(l[1]), x2: X(l[2]), y2: Z(l[3]) }))));
    const COL = ["#e03131", "#4c78d6", "#e08a2e", "#3aa17e", "#b0569e", "#c9b02f", "#4aa3c7", "#7d8a3a"], N = d.racers;
    const trails = COL.slice(0, N).map((c, i) => G.appendChild(sv("polyline", { class: "ar-trail", stroke: c, fill: "none" })));
    const dots = COL.slice(0, N).map((c, i) => { const g = sv("g", { class: "ar-car", "data-i": i }, sv("circle", { r: i ? 6 : 8, fill: c }), sv("text", { y: -9, "text-anchor": "middle" }, i ? String(i) : "P")); G.append(g); return g; });
    const board = el("ol", { className: "ar-board" }), clock = el("span", { className: "wg-dim" });
    const bar = el("div", { className: "ar-seek", role: "progressbar", title: "Click to jump" }, el("i"));
    let f = 0, playing = false, speed = 1, timer = 0, hot = -1;
    const draw = () => {
      const fr = d.frames[f];
      fr.forEach((r, i) => { dots[i].setAttribute("transform", `translate(${X(r[0])},${Z(r[1])})`); dots[i].classList.toggle("hot", i === hot); });
      for (let i = 0; i < N; i++) trails[i].setAttribute("points", d.frames.slice(Math.max(0, f - 25), f + 1).map(r => `${X(r[i][0])},${Z(r[i][1])}`).join(" "));
      const order = fr.map((r, i) => [i, r[3]]).sort((a, b) => b[1] - a[1]);
      board.replaceChildren(...order.map(([i], p) => { const li = el("li", { className: i === hot ? "hot" : "" }, el("b", { style: `background:${COL[i]}`, textContent: i ? i : "P" }), ` ${Math.round(fr[i][2])} mph`, el("span", { className: "ar-sp" }, el("i", { style: `width:${Math.min(100, fr[i][2] / 1.6)}%;background:${COL[i]}` }))); li.onpointerenter = () => { hot = i; draw(); }; li.onpointerleave = () => { hot = -1; draw(); }; return li; }));
      clock.textContent = `${(f * d.step / d.hz).toFixed(1)} s of ${((d.frames.length - 1) * d.step / d.hz).toFixed(0)} s · racer 0 (P) is the car the player would drive, driven here by the same AI`;
      bar.firstChild.style.width = (100 * f / (d.frames.length - 1)) + "%";
    };
    const tick = () => { f = Math.min(d.frames.length - 1, f + speed); if (f >= d.frames.length - 1) stop(); draw(); };
    const stop = () => { playing = false; clearInterval(timer); play.textContent = "Play"; };
    const play = el("button", { type: "button", textContent: "Play", onclick: () => { if (playing) return stop(); if (f >= d.frames.length - 1) f = 0; playing = true; play.textContent = "Pause"; timer = setInterval(tick, 1000 * d.step / d.hz / 2); } });
    const spd = el("button", { type: "button", textContent: "×1", onclick: () => { speed = speed === 1 ? 4 : 1; spd.textContent = "×" + speed; } });
    const rst = el("button", { type: "button", textContent: "Restart", onclick: () => { f = 0; draw(); } });
    bar.onclick = e => { const r = bar.getBoundingClientRect(); f = Math.round((e.clientX - r.left) / r.width * (d.frames.length - 1)); draw(); };
    root.append(el("div", { className: "ar-wrap" }, G, board), el("div", { className: "wg-ctl" }, play, spd, rst), bar, clock);
    draw();
  };

  const WIDGETS = { hash: hashWidget, lzss: lzssWidget, airace: raceWidget };
  const mount = () => document.querySelectorAll(".markdown-section [data-widget]").forEach(r => {
    if (r.dataset.ready) return; r.dataset.ready = "1"; r.classList.add("wg");
    (WIDGETS[r.dataset.widget] || (() => r.append("unknown widget")))(r);
  });
  window.$docsify = window.$docsify || {};
  window.$docsify.plugins = (window.$docsify.plugins || []).concat(hook => hook.doneEach(mount));
})();
