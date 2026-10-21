"use strict";
/* Previews by type: text, textures (DDS decoded here), models (WebGL), audio, Bink video, lanes, saves. */
(function () {
  const { h, $, hex, fmtSize } = V;
  const P = V.previews;

  V.fetchRange = async function (m, off, len) {
    const out = new Uint8Array(len), step = 8 << 20;
    for (let o = 0; o < len; o += step) {
      const n = Math.min(step, len - o);
      out.set(new Uint8Array(await V.api("/api/raw", { ark: m.ark, i: m.i, off: off + o, len: n }, "buf")), o);
    }
    return out;
  };
  const cssVar = n => getComputedStyle(document.documentElement).getPropertyValue(n).trim();
  const b64 = s => { const b = atob(s), a = new Uint8Array(b.length); for (let i = 0; i < b.length; i++) a[i] = b.charCodeAt(i); return a; };

  /* ---- text -------------------------------------------------------------------------------------------------- */
  P.text = async (box, m) => {
    const r = await V.api("/api/text", { ark: m.ark, i: m.i });
    const pre = h("pre", { class: "text", tabindex: "0", text: r.text });
    box.append(h("div", { class: "tool" }, h("button", { class: "btn", "aria-pressed": "false", onclick: e => { pre.classList.toggle("wrap"); e.target.setAttribute("aria-pressed", pre.classList.contains("wrap")); } }, "Wrap lines"),
      h("button", { class: "btn", onclick: () => V.copy(r.text) }, "Copy"), r.truncated ? h("span", { class: "muted", text: "Showing the first 512 KB; the hex view reads the rest." }) : null), pre);
  };

  /* ---- DDS --------------------------------------------------------------------------------------------------- */
  function levelSizes(w, hh, mips, blk, bpp) {
    const s = []; let a = w, b = hh;
    for (let k = 0; k < mips; k++) { s.push(blk ? Math.max(1, (a + 3) >> 2) * Math.max(1, (b + 3) >> 2) * blk : a * b * (bpp >> 3)); a = Math.max(1, a >> 1); b = Math.max(1, b >> 1); }
    return s;
  }
  function parseDDS(d) {
    const dv = new DataView(d.buffer, d.byteOffset, d.byteLength);
    if (dv.getUint32(0, true) !== 0x20534444) throw new Error("not a DDS image");
    const hh = dv.getUint32(12, true), w = dv.getUint32(16, true), mips = Math.max(1, dv.getUint32(28, true));
    const pf = dv.getUint32(80, true), cc = String.fromCharCode(...d.subarray(84, 88)), bpp = dv.getUint32(88, true);
    const masks = [dv.getUint32(92, true), dv.getUint32(96, true), dv.getUint32(100, true), dv.getUint32(104, true)];
    const faces = dv.getUint32(112, true) & 0x200 ? 6 : 1;
    const fourcc = !!(pf & 4), blk = fourcc ? (cc === "DXT1" ? 8 : 16) : 0;
    if (fourcc && !/^DXT[1-5]$/.test(cc)) throw new Error("unsupported FourCC " + cc);
    if (!fourcc && ![8, 16, 24, 32].includes(bpp)) throw new Error("unsupported pixel format");
    const sizes = levelSizes(w, hh, mips, blk, bpp), face = sizes.reduce((x, y) => x + y, 0);
    return { w, h: hh, mips, fmt: fourcc ? cc : `RGB${bpp}`, faces, sizes, face, cc: fourcc ? cc : null, bpp, masks, pf };
  }
  function decodeLevel(d, info, mip, face) {
    let o = 128 + face * info.face + info.sizes.slice(0, mip).reduce((x, y) => x + y, 0);
    const w = Math.max(1, info.w >> mip), hh = Math.max(1, info.h >> mip), out = new Uint8ClampedArray(w * hh * 4);
    if (info.cc) {
      const dx1 = info.cc === "DXT1", alphaMode = dx1 ? 0 : (info.cc === "DXT2" || info.cc === "DXT3") ? 3 : 5;
      const col = new Uint8Array(16), al = new Uint8Array(16);
      for (let by = 0; by < hh; by += 4) for (let bx = 0; bx < w; bx += 4) {
        if (alphaMode === 3) { for (let i = 0; i < 8; i++) { const v = d[o + i]; al[2 * i] = (v & 15) * 17; al[2 * i + 1] = (v >> 4) * 17; } o += 8; }
        else if (alphaMode === 5) {
          const a0 = d[o], a1 = d[o + 1], t = [a0, a1];
          if (a0 > a1) for (let i = 1; i < 7; i++) t.push(((7 - i) * a0 + i * a1) / 7 | 0); else { for (let i = 1; i < 5; i++) t.push(((5 - i) * a0 + i * a1) / 5 | 0); t.push(0, 255); }
          let lo = d[o + 2] | d[o + 3] << 8 | d[o + 4] << 16, hi = d[o + 5] | d[o + 6] << 8 | d[o + 7] << 16;
          for (let i = 0; i < 8; i++) { al[i] = t[(lo >> 3 * i) & 7]; al[8 + i] = t[(hi >> 3 * i) & 7]; }
          o += 8;
        }
        const c0 = d[o] | d[o + 1] << 8, c1 = d[o + 2] | d[o + 3] << 8;
        const e = c => [((c >> 11) & 31) * 255 / 31 | 0, ((c >> 5) & 63) * 255 / 63 | 0, (c & 31) * 255 / 31 | 0];
        const p0 = e(c0), p1 = e(c1), pal = [p0, p1, null, null], trans = dx1 && c0 <= c1;
        if (c0 > c1 || !dx1) { pal[2] = p0.map((v, k) => (2 * v + p1[k]) / 3 | 0); pal[3] = p0.map((v, k) => (v + 2 * p1[k]) / 3 | 0); }
        else { pal[2] = p0.map((v, k) => (v + p1[k]) >> 1); pal[3] = [0, 0, 0]; }
        const bits = d[o + 4] | d[o + 5] << 8 | d[o + 6] << 16 | d[o + 7] << 24;
        o += 8;
        for (let i = 0; i < 16; i++) {
          const x = bx + (i & 3), y = by + (i >> 2); if (x >= w || y >= hh) continue;
          const idx = (bits >>> 2 * i) & 3, p = pal[idx], q = (y * w + x) * 4;
          out[q] = p[0]; out[q + 1] = p[1]; out[q + 2] = p[2];
          out[q + 3] = alphaMode ? al[i] : (trans && idx === 3 ? 0 : 255);
        }
      }
    } else {
      const bytes = info.bpp >> 3, [rm, gm, bm, am] = info.masks, dv = new DataView(d.buffer, d.byteOffset);
      const ext = (v, m) => { if (!m) return 0; let s = 0; while (!((m >>> s) & 1)) s++; const mx = m >>> s; return ((v & m) >>> s) * 255 / mx | 0; };
      for (let i = 0; i < w * hh; i++) {
        let v = 0; for (let k = 0; k < bytes; k++) v |= d[o + i * bytes + k] << 8 * k; v >>>= 0;
        const q = i * 4;
        if (info.bpp === 8 && !rm && !gm) { out[q] = out[q + 1] = out[q + 2] = v; out[q + 3] = 255; continue; }
        out[q] = ext(v, rm); out[q + 1] = ext(v, gm); out[q + 2] = ext(v, bm); out[q + 3] = am ? ext(v, am) : 255;
      }
    }
    return { w, h: hh, data: out };
  }
  V.decodeDDS = { parseDDS, decodeLevel };

  /* ---- textures ---------------------------------------------------------------------------------------------- */
  P.texture = async (box, m, token) => {
    const t = await V.api("/api/tex", { ark: m.ark, i: m.i });
    if (!V.alive(token)) return;
    if (!t.images.length) {
      box.append(h("div", { class: "card" }, h("p", { text: "This container holds texture descriptions only; the pixels are stored separately." }),
        t.sibling ? h("a", { class: "btn", href: "#" + new URLSearchParams({ ark: t.sibling.ark, i: t.sibling.i }), text: "Open " + t.sibling.name }) : null,
        t.entries.length ? V.table([{ h: "hash" }, { h: "format", num: 1 }, { h: "size", num: 1 }, { h: "mips", num: 1, grow: 1 }],
          t.entries.slice(0, 200).map(e => [e.hash, String(e.fmt), `${e.w}×${e.h}`, String(e.mips)])) : null));
      return;
    }
    let cur = 0, mip = 0, face = 0, chan = "rgba", zoom = "fit", base = null, info = null;
    const canvas = h("canvas", { "aria-label": "Texture" }), cbox = h("div", { class: "canvas-box checker" }, canvas);
    const readout = h("div", { class: "selinfo" }), note = h("div", { class: "muted" });
    const chanBtns = ["rgba", "rgb", "r", "g", "b", "a"].map(c => h("button", { class: "btn" + (c === chan ? " on" : ""), "aria-pressed": c === chan, onclick: () => { chan = c; chanBtns.forEach(b => { const on = b.dataset.c === c; b.classList.toggle("on", on); b.setAttribute("aria-pressed", on); }); draw(); }, "data-c": c }, c.toUpperCase()));
    const zoomSel = h("select", { "aria-label": "Zoom", onchange: e => { zoom = e.target.value; draw(); } }, ["fit", "0.25", "0.5", "1", "2", "4", "8"].map(z => h("option", { value: z, text: z === "fit" ? "Fit" : z * 100 + "%" })));
    const mipSel = h("select", { "aria-label": "Mip level", onchange: e => { mip = +e.target.value; load(); } });
    const faceSel = h("select", { "aria-label": "Cube face", onchange: e => { face = +e.target.value; load(); }, hidden: true });
    const sel = h("div", { class: "tool" }, chanBtns, zoomSel, mipSel, faceSel,
      h("button", { class: "btn", onclick: () => canvas.toBlob(b => { const a = h("a", { href: URL.createObjectURL(b), download: `${m.hash || "texture"}_${cur}_mip${mip}.png` }); a.click(); setTimeout(() => URL.revokeObjectURL(a.href), 1000); }) }, "Save PNG"));
    const thumbs = h("div", { class: "thumbs", role: "listbox", "aria-label": "Images in this container" });
    const cache = new Map();
    async function raw(k) {
      const im = t.images[k];
      if (!cache.has(k)) { cache.set(k, V.fetchRange(m, im.off, im.len)); if (cache.size > 6) cache.delete(cache.keys().next().value); }
      return cache.get(k);
    }
    async function load() {
      note.textContent = "Decoding…";
      try {
        const d = await raw(cur); if (!V.alive(token)) return;
        info = V.decodeDDS.parseDDS(d);
        if (!mipSel.options.length || mipSel.dataset.k !== String(cur)) {
          mipSel.textContent = ""; mipSel.dataset.k = cur;
          for (let k = 0; k < info.mips; k++) mipSel.append(h("option", { value: k, text: `mip ${k} (${Math.max(1, info.w >> k)}×${Math.max(1, info.h >> k)})` }));
          faceSel.textContent = ""; for (let k = 0; k < info.faces; k++) faceSel.append(h("option", { value: k, text: "face " + k }));
          faceSel.hidden = info.faces < 2; mip = Math.min(mip, info.mips - 1); face = 0;
        }
        mipSel.value = mip;
        base = V.decodeDDS.decodeLevel(d, info, mip, face);
        const im = t.images[cur];
        note.textContent = `${info.fmt} · ${info.w}×${info.h} · ${info.mips} mips${info.faces > 1 ? " · cube map" : ""} · ${fmtSize(im.len)} at 0x${im.off.toString(16)} in the entry${im.label ? " · table hash " + im.label + " [inferred]" : ""}`;
        draw();
      } catch (e) { note.textContent = ""; note.append(h("span", { class: "err", text: "Cannot decode: " + e.message })); }
    }
    function draw() {
      if (!base) return;
      const { w, h: hh, data } = base, img = new ImageData(w, hh), o = img.data;
      for (let i = 0; i < data.length; i += 4) {
        const r = data[i], g = data[i + 1], b = data[i + 2], a = data[i + 3];
        if (chan === "rgba") { o[i] = r; o[i + 1] = g; o[i + 2] = b; o[i + 3] = a; }
        else if (chan === "rgb") { o[i] = r; o[i + 1] = g; o[i + 2] = b; o[i + 3] = 255; }
        else { const v = chan === "r" ? r : chan === "g" ? g : chan === "b" ? b : a; o[i] = o[i + 1] = o[i + 2] = v; o[i + 3] = 255; }
      }
      canvas.width = w; canvas.height = hh;
      canvas.getContext("2d").putImageData(img, 0, 0);
      const avail = cbox.clientWidth > 40 ? cbox.clientWidth - 2 : 760, z = zoom === "fit" ? Math.min(1, avail / w, 560 / hh) : +zoom;
      canvas.style.width = Math.max(1, Math.round(w * z)) + "px"; canvas.style.height = Math.max(1, Math.round(hh * z)) + "px";
    }
    canvas.addEventListener("pointermove", e => {
      if (!base) return;
      const r = canvas.getBoundingClientRect(), x = Math.floor((e.clientX - r.left) / r.width * base.w), y = Math.floor((e.clientY - r.top) / r.height * base.h);
      if (x < 0 || y < 0 || x >= base.w || y >= base.h) return;
      const q = (y * base.w + x) * 4, d = base.data;
      readout.textContent = `x ${x}  y ${y}  RGBA ${d[q]} ${d[q + 1]} ${d[q + 2]} ${d[q + 3]}  #${hex(d[q], 2)}${hex(d[q + 1], 2)}${hex(d[q + 2], 2)}${hex(d[q + 3], 2)}`;
    });
    canvas.addEventListener("wheel", e => { if (!e.ctrlKey && !e.shiftKey) return; e.preventDefault(); const zs = ["0.25", "0.5", "1", "2", "4", "8"]; const k = zs.indexOf(zoom === "fit" ? "1" : zoom); zoom = zs[Math.max(0, Math.min(zs.length - 1, k + (e.deltaY < 0 ? 1 : -1)))]; zoomSel.value = zoom; draw(); }, { passive: false });
    const ro = new ResizeObserver(() => draw()); ro.observe(cbox);
    V.cleanup = ((p) => () => { ro.disconnect(); p?.(); })(V.cleanup);
    t.images.forEach((im, k) => {
      const c = h("canvas", { width: 78, height: 78 }), b = h("div", { class: "thumb", role: "option", tabindex: "0", "aria-label": `Image ${k}`, "aria-current": k === 0, onclick: () => select(k), onkeydown: e => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); select(k); } } }, c, `#${k} ${im.w}×${im.h}`, h("br"), im.fmt);
      thumbs.append(b);
    });
    function select(k) {
      cur = k; mip = 0; face = 0; mipSel.textContent = "";
      thumbs.querySelectorAll(".thumb").forEach((x, j) => x.setAttribute("aria-current", j === k));
      load();
    }
    box.append(t.images.length > 1 ? thumbs : "", sel, cbox, readout, note);
    if (t.sibling) box.append(h("a", { href: "#" + new URLSearchParams({ ark: t.sibling.ark, i: t.sibling.i }), text: "Related: " + t.sibling.name }));
    const io = new IntersectionObserver(async es => {
      for (const e of es) if (e.isIntersecting) {
        io.unobserve(e.target);
        const k = [...thumbs.children].indexOf(e.target), im = t.images[k];
        try {
          const probe = await V.fetchRange(m, im.off, 128); const inf = V.decodeDDS.parseDDS(probe);
          const full = await V.fetchRange(m, im.off, 128 + inf.sizes[0] + (inf.sizes.length > 1 ? 0 : 0));
          const lv = V.decodeDDS.decodeLevel(full, inf, 0, 0), c = e.target.querySelector("canvas"), tmp = document.createElement("canvas");
          tmp.width = lv.w; tmp.height = lv.h; tmp.getContext("2d").putImageData(new ImageData(lv.data, lv.w, lv.h), 0, 0);
          c.getContext("2d").drawImage(tmp, 0, 0, 78, 78);
        } catch (err) { /* thumbnail stays blank */ }
      }
    }, { root: thumbs });
    [...thumbs.children].forEach(c => io.observe(c));
    V.cleanup = ((p) => () => { io.disconnect(); p?.(); })(V.cleanup);
    await load();
  };

  /* ---- models ------------------------------------------------------------------------------------------------ */
  const mat = {
    persp(f, a, n, fa) { const t = 1 / Math.tan(f / 2); return [t / a, 0, 0, 0, 0, t, 0, 0, 0, 0, (fa + n) / (n - fa), -1, 0, 0, 2 * fa * n / (n - fa), 0]; },
    mul(a, b) { const o = new Array(16).fill(0); for (let i = 0; i < 4; i++) for (let j = 0; j < 4; j++) for (let k = 0; k < 4; k++) o[j * 4 + i] += a[k * 4 + i] * b[j * 4 + k]; return o; },
    look(e, c, u) {
      const z = norm(sub(e, c)), x = norm(cross(u, z)), y = cross(z, x);
      return [x[0], y[0], z[0], 0, x[1], y[1], z[1], 0, x[2], y[2], z[2], 0, -dot(x, e), -dot(y, e), -dot(z, e), 1];
    },
  };
  const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]], dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
  const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
  const norm = a => { const l = Math.hypot(...a) || 1; return [a[0] / l, a[1] / l, a[2] / l]; };

  P.model = async (box, m, token) => {
    const d = await V.api("/api/mesh", { ark: m.ark, i: m.i });
    if (!V.alive(token)) return;
    const canvas = h("canvas", { class: "stage", tabindex: "0", "aria-label": "3D model. Drag to orbit, wheel to zoom, shift-drag to pan." });
    const gl = canvas.getContext("webgl", { antialias: true, alpha: false });
    const list = h("div", { class: "card" });
    const meshes = d.meshes.map((s, k) => {
      const pos = new Float32Array(b64(s.pos).buffer), idx = new Uint32Array(b64(s.idx).buffer);
      const flat = new Float32Array(idx.length * 6);
      for (let t = 0; t < idx.length; t += 3) {
        const A = [pos[idx[t] * 3], pos[idx[t] * 3 + 1], pos[idx[t] * 3 + 2]], B = [pos[idx[t + 1] * 3], pos[idx[t + 1] * 3 + 1], pos[idx[t + 1] * 3 + 2]], C = [pos[idx[t + 2] * 3], pos[idx[t + 2] * 3 + 1], pos[idx[t + 2] * 3 + 2]];
        const n = norm(cross(sub(B, A), sub(C, A)));
        [A, B, C].forEach((v, j) => flat.set([v[0], v[1], v[2], n[0], n[1], n[2]], (t + j) * 6));
      }
      const hue = (parseInt(s.material.slice(0, 4), 16) % 360);
      return { s, flat, on: true, hue, pos, idx, color: hsl(hue, 0.5, 0.62) };
    });
    function hsl(hh, s, l) { const a = s * Math.min(l, 1 - l), f = n => { const k = (n + hh / 30) % 12; return l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1)); }; return [f(0), f(8), f(4)]; }
    const tris = meshes.reduce((x, y) => x + y.s.tris, 0), verts = meshes.reduce((x, y) => x + y.s.verts, 0);
    const mn = d.min, mx = d.max, ctr = mn.map((v, k) => (v + mx[k]) / 2), rad = Math.hypot(...mn.map((v, k) => mx[k] - v)) / 2 || 1;
    let yaw = 0.7, pitch = 0.4, dist = rad * 2.6, pan = [0, 0, 0], wire = false, zUp = false;
    const status = h("div", { class: "muted", text: `${meshes.length} mesh part${meshes.length === 1 ? "" : "s"} · ${verts.toLocaleString()} vertices · ${tris.toLocaleString()} triangles · ${d.draws} draws in the file · ${d.source} · bounds ${mn.map(v => v.toFixed(1))} to ${mx.map(v => v.toFixed(1))}` });
    meshes.forEach((me, k) => list.append(h("label", { style: "display:inline-flex;gap:4px;align-items:center;margin:0 12px 4px 0" },
      h("input", { type: "checkbox", checked: true, onchange: e => { me.on = e.target.checked; frame(); } }),
      h("span", { class: "swatch", style: `background:hsl(${me.hue} 50% 62%)` }), `draw ${me.s.draw} `, h("span", { class: "muted", text: `${me.s.tris} tris · mat ${me.s.material}` }))));
    const tool = h("div", { class: "tool" },
      h("button", { class: "btn", "aria-pressed": "false", onclick: e => { wire = !wire; e.target.classList.toggle("on", wire); e.target.setAttribute("aria-pressed", wire); frame(); } }, "Wireframe"),
      h("button", { class: "btn", "aria-pressed": "false", title: "Treat Z as the vertical axis", onclick: e => { zUp = !zUp; e.target.classList.toggle("on", zUp); e.target.setAttribute("aria-pressed", zUp); frame(); } }, "Z up"),
      h("button", { class: "btn", onclick: () => { yaw = 0.7; pitch = 0.4; dist = rad * 2.6; pan = [0, 0, 0]; frame(); } }, "Reset view"));
    box.append(tool, canvas, status, list);
    if (!gl) { canvas.replaceWith(h("p", { class: "err", text: "WebGL is not available in this browser." })); return; }
    const sh = (t, src) => { const s = gl.createShader(t); gl.shaderSource(s, src); gl.compileShader(s); if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s)); return s; };
    const pr = gl.createProgram();
    gl.attachShader(pr, sh(gl.VERTEX_SHADER, "attribute vec3 p;attribute vec3 n;uniform mat4 mvp;varying vec3 vn;void main(){vn=n;gl_Position=mvp*vec4(p,1.);}"));
    gl.attachShader(pr, sh(gl.FRAGMENT_SHADER, "precision mediump float;varying vec3 vn;uniform vec3 col;uniform vec3 ld;uniform float flat_;void main(){float l=flat_>0.5?1.:0.25+0.75*abs(dot(normalize(vn),ld));gl_FragColor=vec4(col*l,1.);}"));
    gl.linkProgram(pr); gl.useProgram(pr);
    const loc = { p: gl.getAttribLocation(pr, "p"), n: gl.getAttribLocation(pr, "n"), mvp: gl.getUniformLocation(pr, "mvp"), col: gl.getUniformLocation(pr, "col"), ld: gl.getUniformLocation(pr, "ld"), fl: gl.getUniformLocation(pr, "flat_") };
    meshes.forEach(me => { me.buf = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, me.buf); gl.bufferData(gl.ARRAY_BUFFER, me.flat, gl.STATIC_DRAW); me.flat = null; });
    gl.enable(gl.DEPTH_TEST);
    let pending = false;
    function frame() { if (pending) return; pending = true; requestAnimationFrame(render); }
    function render() {
      pending = false;
      const dpr = devicePixelRatio || 1, W = Math.round(canvas.clientWidth * dpr), H = Math.round(canvas.clientHeight * dpr);
      if (canvas.width !== W || canvas.height !== H) { canvas.width = W; canvas.height = H; }
      gl.viewport(0, 0, W, H);
      const bg = cssVar("--panel"), c = bg.startsWith("#") ? [1, 3, 5].map(i => parseInt(bg.slice(i, i + 2), 16) / 255) : [0.1, 0.1, 0.1];
      gl.clearColor(c[0], c[1], c[2], 1); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
      const up = zUp ? [0, 0, 1] : [0, 1, 0];
      const cp = Math.cos(pitch), dirv = zUp ? [Math.cos(yaw) * cp, Math.sin(yaw) * cp, Math.sin(pitch)] : [Math.sin(yaw) * cp, Math.sin(pitch), Math.cos(yaw) * cp];
      const tgt = [ctr[0] + pan[0], ctr[1] + pan[1], ctr[2] + pan[2]], eye = tgt.map((v, k) => v + dirv[k] * dist);
      const mvp = mat.mul(mat.persp(0.8, W / H || 1, rad / 100, rad * 40), mat.look(eye, tgt, up));
      gl.uniformMatrix4fv(loc.mvp, false, new Float32Array(mvp)); gl.uniform3fv(loc.ld, norm(dirv.map((v, k) => v + [0.3, 0.5, 0.2][k])));
      for (const me of meshes) {
        if (!me.on) continue;
        gl.bindBuffer(gl.ARRAY_BUFFER, me.buf);
        gl.enableVertexAttribArray(loc.p); gl.vertexAttribPointer(loc.p, 3, gl.FLOAT, false, 24, 0);
        gl.enableVertexAttribArray(loc.n); gl.vertexAttribPointer(loc.n, 3, gl.FLOAT, false, 24, 12);
        gl.uniform3fv(loc.col, me.color);
        if (wire) { gl.uniform1f(loc.fl, 1); for (let t = 0; t < me.s.tris; t++) gl.drawArrays(gl.LINE_LOOP, t * 3, 3); } else { gl.uniform1f(loc.fl, 0); gl.drawArrays(gl.TRIANGLES, 0, me.s.tris * 3); }
      }
    }
    const ptrs = new Map();
    canvas.addEventListener("pointerdown", e => { canvas.setPointerCapture(e.pointerId); ptrs.set(e.pointerId, [e.clientX, e.clientY]); });
    canvas.addEventListener("pointerup", e => ptrs.delete(e.pointerId)); canvas.addEventListener("pointercancel", e => ptrs.delete(e.pointerId));
    canvas.addEventListener("pointermove", e => {
      const p = ptrs.get(e.pointerId); if (!p) return;
      const dx = e.clientX - p[0], dy = e.clientY - p[1];
      if (ptrs.size === 2) {
        const o = [...ptrs.entries()].find(([k]) => k !== e.pointerId)[1], before = Math.hypot(p[0] - o[0], p[1] - o[1]), after = Math.hypot(e.clientX - o[0], e.clientY - o[1]);
        dist = Math.max(rad * 0.05, Math.min(rad * 30, dist * before / (after || 1)));
      } else if (e.shiftKey || e.button === 2 || e.buttons === 2) {
        const k = dist * 0.0015, s = Math.sin(yaw), c = Math.cos(yaw);
        pan = zUp ? [pan[0] + (s * dx - c * dy * Math.sin(pitch)) * k, pan[1] + (-c * dx - s * dy * Math.sin(pitch)) * k, pan[2] + dy * k * Math.cos(pitch)]
          : [pan[0] - c * dx * k, pan[1] + dy * k, pan[2] + s * dx * k];
      } else { yaw -= dx * 0.008; pitch = Math.max(-1.55, Math.min(1.55, pitch + dy * 0.008)); }
      ptrs.set(e.pointerId, [e.clientX, e.clientY]); frame();
    });
    canvas.addEventListener("contextmenu", e => e.preventDefault());
    canvas.addEventListener("wheel", e => { e.preventDefault(); dist = Math.max(rad * 0.05, Math.min(rad * 30, dist * Math.exp(e.deltaY * 0.001))); frame(); }, { passive: false });
    canvas.addEventListener("keydown", e => { const k = { ArrowLeft: [-0.1, 0], ArrowRight: [0.1, 0], ArrowUp: [0, 0.1], ArrowDown: [0, -0.1] }[e.key]; if (k) { yaw += k[0]; pitch = Math.max(-1.55, Math.min(1.55, pitch + k[1])); frame(); e.preventDefault(); e.stopPropagation(); } });
    const ro = new ResizeObserver(frame); ro.observe(canvas);
    V.onTheme = frame;
    V.cleanup = ((p) => () => { ro.disconnect(); V.onTheme = null; const x = gl.getExtension("WEBGL_lose_context"); x?.loseContext(); p?.(); })(V.cleanup);
    frame();
  };

  /* ---- audio ------------------------------------------------------------------------------------------------- */
  P.audio = async (box, m, token) => {
    const a = await V.api("/api/audio", { ark: m.ark, i: m.i });
    if (!V.alive(token)) return;
    const audio = h("audio", { controls: true, preload: "auto" }), wave = h("canvas", { class: "wave", "aria-label": "Waveform. Click to seek." });
    const info = h("div", { class: "muted" }), tbody = h("tbody");
    let url = null, peaks = null, cur = -1;
    const secs = s => s.rate ? (s.length / s.rate) : null;
    const hasCodec = a.sounds.some(s => s.codec);
    a.sounds.forEach((s, k) => tbody.append(h("tr", { class: "click", tabindex: "0", "data-k": k, onclick: () => pick(k), onkeydown: e => { if (e.key === "Enter") pick(k); } },
      h("td", { class: "num fit", text: s.id }), h("td", {}, h("button", { class: "pbtn", type: "button", title: "Play", "aria-label": "Play " + s.name, text: "\u25B6", onclick: e => { e.stopPropagation(); toggle(k); }, onkeydown: e => e.stopPropagation() }), s.name), h("td", { class: "num fit", text: s.rate ? s.rate + " Hz" : "" }), h("td", { class: "num fit", text: s.channels || "" }),
      h("td", { class: "num fit" + (hasCodec ? "" : " last"), text: secs(s) != null ? secs(s).toFixed(2) + " s" : "" }), hasCodec ? h("td", { class: "fit", text: s.codec || "" }) : null)));
    const heads = [["id", "num fit"], ["name", ""], ["rate", "num fit"], ["ch", "num fit"], ["length", "num fit"]].concat(hasCodec ? [["codec", "fit"]] : []);
    const tbl = h("table", { class: "t" }, h("thead", {}, h("tr", {}, heads.map(([x, c]) => h("th", { class: c, text: x })))), tbody);
    const dl = h("a", { class: "btn", text: "Download WAV", hidden: true });
    box.append(h("div", { class: "tool" }, dl), wave, audio, info, h("div", { class: "card", style: "padding:4px" }, tbl));
    function draw(pos) {
      const dpr = devicePixelRatio || 1, W = wave.width = Math.round(wave.clientWidth * dpr), H = wave.height = Math.round(wave.clientHeight * dpr), g = wave.getContext("2d");
      g.clearRect(0, 0, W, H);
      if (!peaks) return;
      g.fillStyle = cssVar("--accent");
      for (let x = 0; x < W; x++) { const p = peaks[Math.floor(x / W * (peaks.length / 2)) * 2], q = peaks[Math.floor(x / W * (peaks.length / 2)) * 2 + 1]; g.fillRect(x, H / 2 - q * H / 2, 1, Math.max(1, (q - p) * H / 2)); }
      g.fillStyle = cssVar("--muted"); g.fillRect(0, H / 2, W, 1);
      if (pos != null) { g.fillStyle = cssVar("--text"); g.fillRect(Math.round(pos * W), 0, 2, H); }
    }
    const syncBtns = () => tbody.querySelectorAll("tr").forEach((r, j) => {
      const b = r.querySelector(".pbtn"), on = j === cur && !audio.paused && !audio.ended;
      b.textContent = on ? "\u23F8" : "\u25B6"; b.title = on ? "Pause" : "Play";
    });
    const toggle = k => { if (cur === k && audio.src) { if (audio.paused) audio.play().catch(() => {}); else audio.pause(); } else pick(k, true); };
    async function pick(k, play) {
      cur = k; syncBtns();
      tbody.querySelectorAll("tr").forEach((r, j) => r.classList.toggle("sel", j === k));
      info.textContent = "Decoding…"; peaks = null; draw();
      try {
        const buf = await V.api("/api/wav", { ark: m.ark, i: m.i, id: a.sounds[k].id }, "buf");
        if (!V.alive(token) || cur !== k) return;
        const dv = new DataView(buf), ch = dv.getUint16(22, true), rate = dv.getUint32(24, true), n = (buf.byteLength - 44) / 2 / ch | 0;
        const W = 2000, pk = new Float32Array(W * 2);
        for (let x = 0; x < W; x++) {
          let lo = 1, hi = -1; const s0 = Math.floor(x / W * n), s1 = Math.max(s0 + 1, Math.floor((x + 1) / W * n));
          for (let s = s0; s < s1 && s < n; s++) { let v = 0; for (let c = 0; c < ch; c++) v += dv.getInt16(44 + (s * ch + c) * 2, true); v /= 32768 * ch; if (v < lo) lo = v; if (v > hi) hi = v; }
          pk[x * 2] = lo > hi ? 0 : lo; pk[x * 2 + 1] = lo > hi ? 0 : hi;
        }
        peaks = pk;
        if (url) URL.revokeObjectURL(url);
        url = URL.createObjectURL(new Blob([buf], { type: "audio/wav" })); audio.src = url;
        if (play) audio.play().catch(() => {});
        dl.href = url; dl.download = (a.sounds[k].name || "sound").replace(/[^\w.-]+/g, "_") + ".wav"; dl.hidden = false;
        let peak = 0; for (let x = 0; x < W * 2; x++) peak = Math.max(peak, Math.abs(pk[x]));
        info.textContent = `WAV: ${buf.byteLength.toLocaleString()} bytes, ${ch} channel${ch > 1 ? "s" : ""}, ${rate} Hz, ${(n / rate).toFixed(2)} s, peak ${peak.toFixed(2)} (decoded by the Rust crates, played here)`;
        draw(0);
      } catch (e) { info.textContent = ""; info.append(h("span", { class: "err", text: "Cannot decode this sound: " + e.message })); }
    }
    ["play", "pause", "ended"].forEach(ev => audio.addEventListener(ev, syncBtns));
    let raf = 0;
    const tick = () => { if (audio.duration) draw(audio.currentTime / audio.duration); raf = requestAnimationFrame(tick); };
    audio.addEventListener("play", () => { cancelAnimationFrame(raf); tick(); }); audio.addEventListener("pause", () => { cancelAnimationFrame(raf); if (audio.duration) draw(audio.currentTime / audio.duration); });
    wave.addEventListener("click", e => { if (!audio.duration) return; const r = wave.getBoundingClientRect(); audio.currentTime = (e.clientX - r.left) / r.width * audio.duration; draw(audio.currentTime / audio.duration); });
    const rs = () => draw(audio.duration ? audio.currentTime / audio.duration : null); window.addEventListener("resize", rs); V.onTheme = rs;
    V.cleanup = ((p) => () => { cancelAnimationFrame(raf); window.removeEventListener("resize", rs); audio.pause(); if (url) URL.revokeObjectURL(url); V.onTheme = null; p?.(); })(V.cleanup);
    if (a.sounds.length) pick(0);
  };

  /* ---- video ------------------------------------------------------------------------------------------------- */
  P.video = async (box, m, token) => {
    let max = +V.S.frames || 120;
    const v = await V.api("/api/video", { ark: m.ark, i: m.i, max });
    if (!V.alive(token)) return;
    const W = v.w, H = v.h, FS = W * H + 2 * (W >> 1) * (H >> 1), N = v.decodable, CH = 4;
    const canvas = h("canvas", { width: W, height: H, style: "max-width:100%;height:auto;background:#000;border-radius:8px", "aria-label": "Video frame" });
    const g = canvas.getContext("2d"), img = g.createImageData(W, H);
    const slider = h("input", { type: "range", min: 0, max: N - 1, value: 0, "aria-label": "Frame", style: "flex:1;min-width:160px" });
    const label = h("span", { class: "muted", style: "min-width:150px" });
    const cache = new Map(); let f = 0, playing = false, t0 = 0, f0 = 0, raf = 0;
    const T = v.tracks || [], sel = h("select", { "aria-label": "Audio track", disabled: T.length ? null : "" }, ...(T.length ? T : [null]).map((t, k) => h("option", { value: k }, t ? `track ${k} · id ${t.id} · ${t.stereo ? "stereo" : "mono"} · ${t.rate} Hz` : "no audio")));
    let ac = null, src = null, aT0 = 0; const bufs = new Map();
    const stopSound = () => { if (src) { try { src.stop(); } catch (e) { } src.disconnect(); src = null; } };
    async function startSound(from) {
      if (!T.length) return false;
      const k = +sel.value; ac = ac || new AudioContext();
      if (!bufs.has(k)) bufs.set(k, V.api("/api/binkwav", { ark: m.ark, i: m.i, track: k }, "buf").then(b => ac.decodeAudioData(b)));
      const buf = await bufs.get(k); if (!V.alive(token) || !playing) return false;
      await ac.resume(); stopSound(); src = ac.createBufferSource(); src.buffer = buf; src.connect(ac.destination);
      src.start(0, from / v.fps); aT0 = ac.currentTime - from / v.fps; return true;
    }
    const chunk = async c => {
      if (cache.has(c)) return cache.get(c);
      const p = V.api("/api/frames", { ark: m.ark, i: m.i, start: c * CH, count: CH, max }, "buf").then(b => new Uint8Array(b)); cache.set(c, p);
      if (cache.size > 12) cache.delete(cache.keys().next().value); return p;
    };
    async function show(n) {
      n = Math.max(0, Math.min(N - 1, n)); f = n; slider.value = n;
      const c = Math.floor(n / CH), d = await chunk(c); if (!V.alive(token) || f !== n) return;
      const o = (n - c * CH) * FS, Y = d.subarray(o, o + W * H), U = d.subarray(o + W * H, o + W * H + (W >> 1) * (H >> 1)), Vv = d.subarray(o + W * H + (W >> 1) * (H >> 1), o + FS), px = img.data, cw = W >> 1;
      for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
        const yy = 1.164 * (Y[y * W + x] - 16), u = U[(y >> 1) * cw + (x >> 1)] - 128, vv = Vv[(y >> 1) * cw + (x >> 1)] - 128, q = (y * W + x) * 4;
        px[q] = yy + 1.596 * vv; px[q + 1] = yy - 0.392 * u - 0.813 * vv; px[q + 2] = yy + 2.017 * u; px[q + 3] = 255;
      }
      g.putImageData(img, 0, 0);
      label.textContent = `frame ${n + 1} / ${N}  ·  ${(n / v.fps).toFixed(2)} s`;
      if (c * CH + CH < N) chunk(c + 1).catch(() => { });
    }
    async function loop(ts) {
      if (!playing) return;
      const target = src ? Math.floor((ac.currentTime - aT0) * v.fps) : f0 + Math.floor((ts - t0) / 1000 * v.fps);
      if (target >= N) { playing = false; stopSound(); btn.textContent = "Play"; return; }
      if (target !== f) await show(target);
      raf = requestAnimationFrame(loop);
    }
    const btn = h("button", { class: "btn", onclick: async () => { playing = !playing; btn.textContent = playing ? "Pause" : "Play"; stopSound(); if (playing) { if (f >= N - 1) f = 0; f0 = f; try { await startSound(f); } catch (e) { src = null; } if (!playing) return; t0 = performance.now(); raf = requestAnimationFrame(loop); } } }, "Play");
    const step = d => h("button", { class: "btn", "aria-label": `Step ${d} frames`, onclick: () => { playing = false; stopSound(); btn.textContent = "Play"; show(f + d); } }, (d > 0 ? "+" : "") + d);
    slider.addEventListener("input", () => { playing = false; stopSound(); btn.textContent = "Play"; show(+slider.value); });
    box.append(h("div", { class: "tool" }, h("span", { class: "chip", text: `Bink ${v.rev} · ${W}×${H} · ${v.fps.toFixed(2)} fps · ${v.frames} frames` }),
      N < v.frames ? h("button", { class: "btn", onclick: () => V.go({ frames: String(max + 120) }) }, `Decode more (${N} of ${v.frames} shown)`) : null),
      canvas, h("div", { class: "tool", style: "margin-top:8px" }, step(-10), step(-1), btn, step(1), step(10), slider, label),
      h("div", { class: "tool", style: "margin-top:8px" }, h("span", { class: "chip", text: T.length ? `${T.length} audio track${T.length > 1 ? "s" : ""}` : "no audio track" }), sel),
      h("p", { class: "muted", text: "Frames come from the Rust Bink decoder (YUV 4:2:0), converted to RGB here. Sound: the chosen track is decoded on the server (WAV) and played with WebAudio, which also clocks the video while playing." }));
    V.cleanup = ((p) => () => { playing = false; stopSound(); ac?.close(); cancelAnimationFrame(raf); p?.(); })(V.cleanup);
    await show(0);
  };

  /* ---- lanes (.lip) ------------------------------------------------------------------------------------------ */
  P.lip = async (box, m, token) => {
    const d = await V.api("/api/lip", { ark: m.ark, i: m.i });
    if (!V.alive(token)) return;
    const canvas = h("canvas", { class: "stage", "aria-label": "AI track seen from above" }), info = h("div", { class: "selinfo", text: "Drag to pan, wheel to zoom, click a node." });
    let xs = d.nodes.map(p => p[0]), zs = d.nodes.map(p => p[2]);
    const mnx = Math.min(...xs), mxx = Math.max(...xs), mnz = Math.min(...zs), mxz = Math.max(...zs);
    let sc = 1, cx = (mnx + mxx) / 2, cz = (mnz + mxz) / 2, sel = -1, fit = true;
    const secOf = new Array(d.links.length).fill(0); d.sections.forEach((s, k) => { for (let l = s[0]; l <= s[1] && l < secOf.length; l++) secOf[l] = k; });
    function draw() {
      const dpr = devicePixelRatio || 1, W = canvas.width = Math.round(canvas.clientWidth * dpr), H = canvas.height = Math.round(canvas.clientHeight * dpr), g = canvas.getContext("2d");
      if (fit) sc = Math.min(W / (mxx - mnx + 1), H / (mxz - mnz + 1)) * 0.9;
      const X = x => W / 2 + (x - cx) * sc, Y = z => H / 2 + (z - cz) * sc;
      g.fillStyle = cssVar("--panel"); g.fillRect(0, 0, W, H);
      g.lineWidth = Math.max(1, dpr);
      d.links.forEach((l, k) => { const a = d.nodes[l[0]], b = d.nodes[l[1]]; if (!a || !b) return; g.strokeStyle = `hsl(${(secOf[k] * 47) % 360} 60% ${cssVar("--bg") < "#888" ? 62 : 42}%)`; g.beginPath(); g.moveTo(X(a[0]), Y(a[2])); g.lineTo(X(b[0]), Y(b[2])); g.stroke(); });
      g.fillStyle = cssVar("--muted"); d.nodes.forEach(p => g.fillRect(X(p[0]) - 1, Y(p[2]) - 1, 2 * dpr, 2 * dpr));
      if (sel >= 0) { g.strokeStyle = cssVar("--accent"); g.lineWidth = 3 * dpr; g.beginPath(); g.arc(X(d.nodes[sel][0]), Y(d.nodes[sel][2]), 7 * dpr, 0, 7); g.stroke(); }
    }
    let drag = null;
    canvas.addEventListener("pointerdown", e => { canvas.setPointerCapture(e.pointerId); drag = [e.clientX, e.clientY, false]; });
    canvas.addEventListener("pointermove", e => { if (!drag) return; const dpr = devicePixelRatio || 1; cx -= (e.clientX - drag[0]) * dpr / sc; cz -= (e.clientY - drag[1]) * dpr / sc; if (Math.abs(e.clientX - drag[0]) + Math.abs(e.clientY - drag[1]) > 2) drag[2] = true; drag[0] = e.clientX; drag[1] = e.clientY; fit = false; draw(); });
    canvas.addEventListener("pointerup", e => {
      if (drag && !drag[2]) {
        const r = canvas.getBoundingClientRect(), dpr = devicePixelRatio || 1, x = (e.clientX - r.left) * dpr, y = (e.clientY - r.top) * dpr;
        let best = -1, bd = 1e12; d.nodes.forEach((p, k) => { const dx = canvas.width / 2 + (p[0] - cx) * sc - x, dz = canvas.height / 2 + (p[2] - cz) * sc - y, q = dx * dx + dz * dz; if (q < bd) { bd = q; best = k; } });
        sel = best; const n = d.nodes[best]; info.textContent = `node ${best}  position ${n.map(v => v.toFixed(1))}  width ${d.width[best]}  section ${d.links.findIndex(l => l[0] === best) >= 0 ? secOf[d.links.findIndex(l => l[0] === best)] : "-"}`; draw();
      }
      drag = null;
    });
    canvas.addEventListener("wheel", e => { e.preventDefault(); fit = false; sc *= Math.exp(-e.deltaY * 0.0015); draw(); }, { passive: false });
    const rs = () => draw(); window.addEventListener("resize", rs); V.onTheme = rs;
    V.cleanup = ((p) => () => { window.removeEventListener("resize", rs); V.onTheme = null; p?.(); })(V.cleanup);
    box.append(h("div", { class: "tool" }, h("span", { class: "chip", text: `${d.nodes.length} nodes · ${d.links.length} links · ${d.sections.length} sections` }), h("button", { class: "btn", onclick: () => { fit = true; cx = (mnx + mxx) / 2; cz = (mnz + mxz) / 2; draw(); } }, "Fit")), canvas, info);
    requestAnimationFrame(draw);
  };

  /* ---- saves ------------------------------------------------------------------------------------------------- */
  P.sav = async (box, m, token) => {
    const d = await V.api("/api/sav", { ark: m.ark, i: m.i });
    if (!V.alive(token)) return;
    const node = (n, depth) => {
      const det = h("details", { open: depth < 2 }, h("summary", {}, n.name, h("span", { class: "muted", text: `  ${n.fields.length} field${n.fields.length === 1 ? "" : "s"}${n.children.length ? ", " + n.children.length + " sub-section" + (n.children.length > 1 ? "s" : "") : ""}${n.opaque ? ", " + n.opaque + " opaque bytes" : ""}` })));
      n.fields.forEach(([k, v]) => det.append(h("div", { class: "fld" }, h("b", { text: k + " = " }), typeof v === "number" ? +v.toPrecision(8) : String(v))));
      n.children.forEach(c => det.append(node(c, depth + 1)));
      return det;
    };
    box.append(h("div", { class: "tool" }, h("span", { class: "chip", text: `${d.size.toLocaleString()} bytes` }), h("span", { class: "muted", text: "Read-only view of the player's own file. Password fields are hidden." })),
      h("div", { class: "card tree" }, d.tree.children.map(c => node(c, 0))));
  };
})();
