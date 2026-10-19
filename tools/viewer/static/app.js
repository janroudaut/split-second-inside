"use strict";
/* Split/Second data viewer: shell (routing, tree, search, hex, info). Previews live in previews.js. */
const V = {
  S: { ark: "", i: -1, tab: "", off: 0, sel: "", q: "", kind: "", grade: "", anon: "", scope: "", frames: "", view: "", mode: "", by: "", grp: "", mf: "", sz: "", tree: "" },
  meta: null, archives: [], previews: {}, dirEls: {}, listCtx: [], seq: 0,
};
const $ = (s, r = document) => r.querySelector(s);
const PAGE = 4096;

function h(tag, attrs, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v == null || v === false) continue;
    if (k === "class") e.className = v;
    else if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
    else if (k === "text") e.textContent = v;
    else e.setAttribute(k, v === true ? "" : v);
  }
  for (const c of kids.flat()) if (c != null) e.append(c);
  return e;
}
V.h = h; V.$ = $;
const fmtSize = n => n < 1024 ? n + " B" : n < 1 << 20 ? (n / 1024).toFixed(1) + " KB" : n < 1 << 30 ? (n / (1 << 20)).toFixed(1) + " MB" : (n / (1 << 30)).toFixed(2) + " GB";
const hex = (n, w = 8) => n.toString(16).padStart(w, "0");
V.fmtSize = fmtSize; V.hex = hex;

/* one hue per known type, shared by badges, chips, cards and the size map; hue 0 saturation 0 = neutral */
const KIND_HUE = { r0108: 225, streamtex: 125, sxet: 185, stream: 28, irds: 275, txt: 48, xml: 72, rdhs: 320, cxf: 350, w57: 10, gfx: 160, fev: 250, tonic: 100, fsb: 298, lip: 205, bik: 0, cfg: 110 };
const KIND_NEUTRAL = new Set(["bin", "empty"]);
V.kindHue = k => { if (k in KIND_HUE) return KIND_HUE[k]; let x = 7; for (const c of String(k)) x = (x * 31 + c.charCodeAt(0)) >>> 0; return x % 360; };
V.kindStyle = k => `--kh:${V.kindHue(k)};--ks:${KIND_NEUTRAL.has(k) ? 0 : 1}`;
V.kindSat = k => KIND_NEUTRAL.has(k) ? 0 : 1;

V.api = async function (path, params, kind = "json", signal) {
  const u = path + (params ? "?" + new URLSearchParams(params) : "");
  const r = await fetch(u, { signal });
  if (!r.ok) {
    let m = r.statusText;
    try { m = (await r.json()).error || m; } catch (e) { /* not json */ }
    throw new Error(m);
  }
  return kind === "json" ? r.json() : r.arrayBuffer();
};

function toast(msg) {
  const t = $("#toast"); t.textContent = msg; t.classList.add("show");
  clearTimeout(toast.t); toast.t = setTimeout(() => t.classList.remove("show"), 1600);
}
V.toast = toast;
V.copy = async text => {
  try { await navigator.clipboard.writeText(text); toast("Copied"); } catch (e) {
    const ta = h("textarea", { style: "position:fixed;opacity:0" }); ta.value = text; document.body.append(ta); ta.select();
    try { document.execCommand("copy"); toast("Copied"); } catch (e2) { toast("Copy failed"); } ta.remove();
  }
};

/* ---- routing: the hash is the whole state -------------------------------------------------------------------- */
function readHash() {
  const p = new URLSearchParams(location.hash.slice(1));
  const S = { ark: "", i: -1, tab: "", off: 0, sel: "", q: "", kind: "", grade: "", anon: "", scope: "", frames: "", view: "", mode: "", by: "", grp: "", mf: "", sz: "", tree: "" };
  for (const k of Object.keys(S)) if (p.has(k)) S[k] = p.get(k);
  S.i = p.has("i") ? parseInt(p.get("i"), 10) : -1;
  S.off = p.has("off") ? parseInt(p.get("off"), 10) || 0 : 0;
  return S;
}
function writeHash(S) {
  const p = new URLSearchParams();
  for (const [k, v] of Object.entries(S)) {
    if (v === "" || v == null || (k === "i" && v < 0) || (k === "off" && !v)) continue;
    p.set(k, v);
  }
  return "#" + p.toString();
}
/* " › folder" buttons for an archive path (each opens the archives map at that folder), then the file (opens its map) */
V.pathCrumbs = function (ark, toMap, fileLast) {
  const parts = ark.split("/"), out = [];
  parts.forEach((p, k) => {
    out.push(" › ");
    if (k === parts.length - 1) out.push(fileLast ? h("b", { text: p }) : h("button", { onclick: toMap({ ark, grp: "" }) }, p));
    else out.push(h("button", { onclick: toMap({ ark: "", grp: parts.slice(0, k + 1).join("/") }) }, p));
  });
  return out;
};
/* real URL of a view: cross-links are <a href> so that copy, middle click and "open in a new tab" work */
V.href = patch => {
  const S = Object.fromEntries(Object.keys(V.S).map(k => [k, ""])); S.i = -1; S.off = 0;
  return writeHash(Object.assign(S, { tree: V.S.tree }, patch));
};
/* click on a link-bearing row: plain click navigates in place, modified click is left to the browser */
const navClick = (e, patch) => {
  if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
  e.preventDefault(); document.body.classList.remove("menu-open"); V.go(patch);
};
/* table with a sticky header; cols = [{h, num, grow}], rows = [[cell...]] (cell: string or node), attrs(k) -> tr attributes.
   numeric columns align right with their header; every column but `grow` shrinks to its content */
V.table = (cols, rows, attrs) => {
  const cls = c => (c.num ? "num " : "") + (c.grow ? "" : "fit");
  return h("table", { class: "t" }, h("thead", {}, h("tr", {}, cols.map(c => h("th", { class: cls(c), text: c.h })))),
    h("tbody", {}, rows.map((r, k) => h("tr", attrs ? attrs(k) : {}, r.map((v, j) => h("td", { class: cls(cols[j]) }, v))))));
};
V.go = function (patch, replace) {
  const S = Object.assign({}, V.S, patch);
  const hh = writeHash(S);
  if (replace) { history.replaceState(null, "", hh); V.apply(); } else if (hh !== location.hash) location.hash = hh; else V.apply();
};

/* ---- start --------------------------------------------------------------------------------------------------- */
V.start = async function () {
  initTheme();
  try {
    const [arks, kinds] = await Promise.all([V.api("/api/archives"), V.api("/api/kinds")]);
    V.archives = arks; V.kinds = kinds;
    const ks = $("#kind"); kinds.forEach(k => ks.append(h("option", { value: k.kind, text: `${k.kind} (${k.count})${k.desc ? " - " + k.desc : ""}`, title: k.desc })));
    const sc = $("#scope"); arks.forEach(a => sc.append(h("option", { value: a.id, text: a.label || a.id })));
    buildStats(arks, kinds);
    buildRoots();
  } catch (e) { $("#tree").append(h("p", { class: "err", style: "padding:12px", text: "Cannot reach the server: " + e.message })); return; }
  window.addEventListener("hashchange", () => V.apply());
  wireUi();
  V.apply();
  coverage();
};
/* resolved / total of every cross-reference relation, measured when the graph was built */
async function coverage() {
  const box = h("div", { class: "card cov" }, h("h3", { text: "Cross-references" }), h("p", { class: "muted", text: "Building the reference index (first start only)…" }));
  $("#welcome").append(box);
  for (let t = 0; t < 90; t++) {
    let r; try { r = await V.api("/api/refsum"); } catch (e) { return; }
    if (r.ready) {
      box.textContent = "";
      box.append(h("h3", { text: `Cross-references (${r.edges.toLocaleString()} links between entries)` }), V.table([{ h: "Relation", grow: 1 }, { h: "Basis" }, { h: "Resolved", num: 1 }, { h: "Total", num: 1 }, { h: "%", num: 1 }],
        r.relations.map(x => [x.label, h("small", { class: "muted", text: x.basis }), x.resolved.toLocaleString(), x.total.toLocaleString(), (100 * x.resolved / Math.max(1, x.total)).toFixed(1)])));
      return;
    }
    if (r.error) { box.lastChild.textContent = "Reference index failed: " + r.error; return; }
    await new Promise(res => setTimeout(res, 2000));
  }
}

function buildStats(arks, kinds) {
  const real = arks.filter(a => !a.id.startsWith("@"));
  const total = real.reduce((s, a) => s + a.entries, 0), named = real.reduce((s, a) => s + a.named, 0);
  const st = $("#stats");
  const card = (b, s, f, tag, spec) => {
    if (spec && f) { const go = f; f = () => (Object.entries(spec).every(([k, v]) => V.S[k] === v) ? V.go(Object.fromEntries(Object.keys(spec).map(k => [k, ""]))) : go()); }
    const c = h(f ? "button" : "div", { class: "stat" + (f ? " act" : ""), onclick: f || null }, h("b", { text: b }), h("span", { text: s }));
    if (tag) c.append(h("i", { class: "tag", text: tag }));
    if (spec) c._spec = spec;
    if (spec?.kind) { c.classList.add("kcard"); c.style.cssText = V.kindStyle(spec.kind); }
    return c;
  };
  st.append(card("Size map", "treemap of archives and entries", () => V.go({ view: "map", ark: "", i: -1, grp: "" })), card(real.length, "archives"), card(total.toLocaleString(), "entries"),
    card(named.toLocaleString(), "with a resolved name"),
    card((total - named).toLocaleString(), "anonymous", () => V.go({ anon: "1", q: "", i: -1, ark: "" }), null, { anon: "1" }));
  kinds.slice(0, 8).forEach(k => st.append(card(k.count.toLocaleString(), k.kind, () => V.go({ kind: k.kind, q: "", anon: "", i: -1, ark: "" }), null, { kind: k.kind })));
  if (V.S) markStats();
}
function markStats() {
  const S = V.S;
  for (const c of $("#stats").children) if (c._spec) { const on = Object.entries(c._spec).every(([k, v]) => S[k] === v); c.classList.toggle("on", on); }
}

/* ---- tree ---------------------------------------------------------------------------------------------------- */
function buildRoots() {
  const t = $("#tree"); t.textContent = "";
  for (const a of V.archives) t.append(dirNode(a.id, "", a.label || a.id.split("/").pop(), a.entries, a.size));
  t.addEventListener("keydown", treeKeys);
}
function dirNode(ark, dir, label, count, size) {
  const key = ark + "|" + dir;
  const kids = h("div", { class: "children", role: "group", hidden: true });
  const tw = h("span", { class: "twisty", text: "▸" });
  const node = h("div", { class: "node", role: "treeitem", tabindex: "-1", "aria-expanded": "false", "data-key": key, style: `--d:${dir ? dir.split("/").length : 0}` },
    tw, h("span", { class: "lbl", text: label, title: dir === "" ? ark : label }), h("span", { class: "cnt", text: dir === "" && size ? fmtSize(size) + " · " + count.toLocaleString() : count.toLocaleString() }));
  const wrap = h("div", {}, node, kids);
  const rec = { node, kids, wrap, loaded: false, open: false, ark, dir };
  rec.toggle = async (force) => {
    rec.open = force == null ? !rec.open : force;
    node.setAttribute("aria-expanded", rec.open);
    tw.textContent = rec.open ? "▾" : "▸"; kids.hidden = !rec.open;
    if (rec.open && !rec.loaded) {
      rec.loaded = true; kids.append(h("div", { class: "loading", text: "Loading…" }));
      try {
        const r = await V.api("/api/ls", { ark, dir });
        kids.textContent = "";
        r.dirs.forEach(d => kids.append(dirNode(ark, dir ? dir + "/" + d.name : d.name, d.name, d.count)));
        r.files.forEach(f => kids.append(fileNode(ark, f)));
        if (r.more) kids.append(h("div", { class: "muted more", text: `${r.more} more entries: use the search` }));
      } catch (e) { rec.loaded = false; kids.textContent = ""; kids.append(h("div", { class: "err more", text: e.message })); }
    }
    return rec;
  };
  node.addEventListener("click", () => rec.toggle());
  V.dirEls[key] = rec;
  return wrap;
}
function fileNode(ark, f) {
  const base = f.name ? f.name.split("/").pop() : f.hash;
  const n = h("div", { class: "node file" + (f.name ? "" : " anon"), role: "treeitem", tabindex: "-1", "data-ark": ark, "data-i": f.i, title: f.name || f.hash },
    h("span", { class: "twisty" }), h("a", { class: "lbl", href: V.href({ ark, i: f.i }), text: base, draggable: "false" }), h("span", { class: "badge kc", style: V.kindStyle(f.kind), text: f.kind }));
  n.addEventListener("click", e => navClick(e, { ark, i: f.i, off: 0, sel: "" }));
  return n;
}
function treeKeys(e) {
  const vis = [...e.currentTarget.querySelectorAll(".node")].filter(n => !n.closest("[hidden]"));
  const cur = document.activeElement.closest(".node"); if (!cur) return;
  const k = vis.indexOf(cur);
  if (e.key === "ArrowDown") { (vis[k + 1] || cur).focus(); e.preventDefault(); }
  else if (e.key === "ArrowUp") { (vis[k - 1] || cur).focus(); e.preventDefault(); }
  else if (e.key === "ArrowRight" && cur.toggle) { cur.toggle(true); e.preventDefault(); }
  else if (e.key === "ArrowLeft" && cur.toggle) { cur.toggle(false); e.preventDefault(); }
  else if (e.key === "ArrowRight" && cur.dataset.key) { V.dirEls[cur.dataset.key].toggle(true); e.preventDefault(); }
  else if (e.key === "ArrowLeft" && cur.dataset.key) { V.dirEls[cur.dataset.key].toggle(false); e.preventDefault(); }
  else if (e.key === "Enter" || e.key === " ") { cur.click(); e.preventDefault(); }
}
async function reveal(ark, name) {
  let rec = V.dirEls[ark + "|"]; if (!rec) return;
  await rec.toggle(true);
  const parts = name ? name.split("/") : ["_unnamed", "-"];
  let dir = "";
  for (const p of parts.slice(0, -1)) {
    dir = dir ? dir + "/" + p : p;
    const r = V.dirEls[ark + "|" + dir]; if (!r) break;
    if (!r.open) await r.toggle(true); else if (!r.loaded) await r.toggle(true);
  }
}
function markSelected() {
  document.querySelectorAll('.node[aria-selected="true"]').forEach(n => n.removeAttribute("aria-selected"));
  const n = document.querySelector(`.node[data-ark="${CSS.escape(V.S.ark)}"][data-i="${V.S.i}"]`);
  if (n) {
    let d = 0; for (let p = n.parentElement; p && p.id !== "side"; p = p.parentElement) if (p.classList.contains("children")) d++;
    $("#side").style.scrollPaddingTop = 34 + d * 26 + 4 + "px";
    n.setAttribute("aria-selected", "true"); n.scrollIntoView({ block: "nearest" });
  }
}

/* map navigation drives the sidebar: the archive, folder or type shown by the map is opened, marked and scrolled under the pinned headers */
function markHere(nodes) {
  document.querySelectorAll(".node.here").forEach(n => n.classList.remove("here"));
  if (!nodes?.length) return;
  nodes.forEach(n => { n.classList.add("here"); n.setAttribute("aria-current", "location"); });
  const n = nodes[0], d = parseInt(n.style.getPropertyValue("--d") || "0", 10) || 0;
  $("#side").style.scrollPaddingTop = 34 + d * 26 + 4 + "px";
  (n.parentElement || n).scrollIntoView({ block: "start" });
}
let syncSeq = 0;
async function syncMap() {
  const S = V.S, my = ++syncSeq;
  if (filtering(S)) return;
  const done = nodes => { if (my === syncSeq) requestAnimationFrame(() => markHere(nodes)); };
  if (!S.ark) {
    const g = S.grp;
    const ids = V.archives.filter(a => !a.id.startsWith("@") && g && (a.id === g || a.id.startsWith(g + "/")));
    const els = S.tree === "type" ? [] : ids.map(a => V.dirEls[a.id + "|"]?.node).filter(Boolean);
    return done(els);
  }
  if (S.tree === "type") {
    const a = V.typeEls[S.ark + "|"]; if (!a) return;
    await a.toggle(true);
    const kind = S.by !== "dir" && S.grp ? S.grp.split("/")[0] : "", k = kind && V.typeEls[S.ark + "|" + kind];
    if (k) await k.toggle(true);
    return done([k || a]);
  }
  let rec = V.dirEls[S.ark + "|"]; if (!rec) return;
  await rec.toggle(true);
  if (S.by === "dir" && S.grp && S.grp !== "anonymous") {
    let dir = "";
    for (const p of S.grp.split("/")) {
      dir = dir ? dir + "/" + p : p;
      const r = V.dirEls[S.ark + "|" + dir]; if (!r) break;
      await r.toggle(true); rec = r;
    }
  }
  done([rec.node]);
}

/* query syntax shared with /api/search: plain substring, glob (* ?, whole name or hash), or /regex/ (case-insensitive; /regex/c is case-sensitive) */
V.MATCH_HINT = "text, *glob* (* and ?) or /regex/ (/re/c is case-sensitive); matches the full name and the hash";
V.matcher = q => {
  q = (q || "").trim(); if (!q) return null;
  let re;
  try {
    const m = /^\/(.+)\/(c?)$/.exec(q);
    if (m) re = new RegExp(m[1], m[2] ? "" : "i");
    else if (/[*?]/.test(q)) re = new RegExp("^" + q.replace(/[.+^${}()|[\]\\]/g, "\\$&").replace(/\*/g, ".*").replace(/\?/g, ".") + "$", "i");
  } catch (e) { return { err: "Invalid pattern: " + e.message, test: () => false }; }
  const low = q.toLowerCase();
  return { re, test: xs => xs.some(x => x != null && (re ? re.test(x) : x.toLowerCase().includes(low))) };
};
/* ---- search -------------------------------------------------------------------------------------------------- */
const filtering = S => !!(S.q || S.kind || S.grade || S.anon);
function hl(text, q) {
  const m = V.matcher(q);
  if (!m) return text;
  if (!m.re) { const k = text.toLowerCase().indexOf(q.trim().toLowerCase()); return k < 0 ? text : [text.slice(0, k), h("mark", { text: text.slice(k, k + q.trim().length) }), text.slice(k + q.trim().length)]; }
  const g = new RegExp(m.re.source.replace(/^\^|\$$/g, ""), m.re.flags + "g"), out = []; let last = 0, x;
  while ((x = g.exec(text)) && x[0]) { out.push(text.slice(last, x.index), h("mark", { text: x[0] })); last = x.index + x[0].length; }
  return last ? [...out, text.slice(last)] : text;
}
function resNode(x) {
  const n = h("div", { class: "node res file" + (x.name ? "" : " anon"), role: "treeitem", tabindex: "-1", "data-ark": x.ark, "data-i": x.i },
    h("a", { class: "lbl", href: V.href({ ark: x.ark, i: x.i }), draggable: "false" }, hl(x.name || x.hash || "?", V.S.q), h("small", { class: "sub", text: `${x.ark} · #${x.i} · ${fmtSize(x.size)}${x.name && x.hash ? " · " + x.hash : ""}` })),
    h("span", { class: "badge kc", style: V.kindStyle(x.kind), text: x.kind }));
  n.addEventListener("click", e => navClick(e, { ark: x.ark, i: x.i, off: 0, sel: "" }));
  return n;
}
/* "group by type" tree: archives > types present in the archive > its entries of that type, paged */
const TPAGE = 200;
V.typeEls = {};
function typeArchive(a) {
  const kids = h("div", { class: "children", role: "group", hidden: true });
  const tw = h("span", { class: "twisty", text: "▸" });
  const node = h("div", { class: "node", role: "treeitem", tabindex: "-1", "aria-expanded": "false", "data-tkey": a.id + "|", style: "--d:0" },
    tw, h("span", { class: "lbl", text: a.label || a.id.split("/").pop(), title: a.id }), h("span", { class: "cnt", text: fmtSize(a.size) + " · " + a.entries.toLocaleString() }));
  const rec = { open: false, loaded: null, kids };
  node.toggle = async force => {
    rec.open = force == null ? !rec.open : force;
    node.setAttribute("aria-expanded", rec.open); tw.textContent = rec.open ? "▾" : "▸"; kids.hidden = !rec.open;
    if (rec.open && !rec.loaded) rec.loaded = (async () => {
      kids.append(h("div", { class: "loading", text: "Loading…" }));
      try { const ts = await V.api("/api/types", { ark: a.id }); kids.textContent = ""; ts.forEach(k => kids.append(typeKind(a.id, k))); }
      catch (e) { rec.loaded = null; kids.textContent = ""; kids.append(h("div", { class: "err more", text: e.message })); }
    })();
    await rec.loaded;
  };
  node.addEventListener("click", () => node.toggle());
  V.typeEls[a.id + "|"] = node;
  return h("div", {}, node, kids);
}
function typeFile(ark, f) {
  const slash = f.name ? f.name.lastIndexOf("/") : -1;
  const n = h("div", { class: "node file" + (f.name ? "" : " anon"), role: "treeitem", tabindex: "-1", "data-ark": ark, "data-i": f.i, title: f.name || f.hash },
    h("span", { class: "twisty" }), h("a", { class: "lbl", href: V.href({ ark, i: f.i }), draggable: "false" }, f.name ? f.name.slice(slash + 1) : f.hash, slash > 0 ? h("small", { class: "sub", text: f.name.slice(0, slash) }) : null));
  n.addEventListener("click", e => navClick(e, { ark, i: f.i, off: 0, sel: "" }));
  return n;
}
function typeKind(ark, k, byArk) {
  const kids = h("div", { class: "children", role: "group", hidden: true });
  const tw = h("span", { class: "twisty", text: "▸" });
  const node = h("div", { class: "node", role: "treeitem", tabindex: "-1", "aria-expanded": "false", "data-tkey": (byArk ? "r|" : "") + ark + "|" + k.kind, title: byArk ? ark : k.desc || k.kind, style: "--d:1" },
    tw, ...(byArk ? [h("span", { class: "lbl", text: k.label }), h("span", { class: "cnt", text: k.count.toLocaleString() })]
      : [h("span", { class: "badge kc", style: V.kindStyle(k.kind), text: k.kind }), h("span", { class: "lbl muted", text: k.desc || "" }), h("span", { class: "cnt", text: k.count.toLocaleString() })]));
  let n = 0, open = false, busy = null;
  const more = (upto) => busy = (async () => {
    kids.querySelector(".more")?.remove();
    const ld = h("div", { class: "loading", text: "Loading…" }); kids.append(ld);
    try {
      const r = await V.api("/api/typelist", { ark, kind: k.kind, limit: TPAGE, offset: n, ...(upto != null ? { upto } : {}) });
      ld.remove(); r.rows.forEach(x => kids.append(typeFile(ark, x))); n += r.rows.length;
      if (n < r.total) kids.append(h("button", { class: "btn more", text: `Show more (${(r.total - n).toLocaleString()} left)`, onclick: () => more() }));
      markSelected();
    } catch (e) { ld.remove(); kids.append(h("div", { class: "err more", text: e.message })); }
  })();
  node.toggle = async (force, upto) => {
    open = force == null ? !open : force;
    node.setAttribute("aria-expanded", open); tw.textContent = open ? "▾" : "▸"; kids.hidden = !open;
    if (open && !n) await more(upto); else if (busy) await busy;
  };
  node.addEventListener("click", () => node.toggle());
  if (!byArk) V.typeEls[ark + "|" + k.kind] = node;
  return h("div", {}, node, kids);
}
/* no archive open: the roots are the types; a type lists the archives that hold it, then its entries */
function typeRoot(k) {
  const kids = h("div", { class: "children", role: "group", hidden: true });
  const tw = h("span", { class: "twisty", text: "▸" });
  const node = h("div", { class: "node", role: "treeitem", tabindex: "-1", "aria-expanded": "false", title: k.desc || k.kind, style: "--d:0" },
    tw, h("span", { class: "badge kc", style: V.kindStyle(k.kind), text: k.kind }), h("span", { class: "lbl muted", text: k.desc || "" }), h("span", { class: "cnt", text: k.count.toLocaleString() }));
  let open = false, loaded = false;
  node.toggle = async force => {
    open = force == null ? !open : force;
    node.setAttribute("aria-expanded", open); tw.textContent = open ? "▾" : "▸"; kids.hidden = !open;
    if (open && !loaded) {
      loaded = true; kids.append(h("div", { class: "loading", text: "Loading…" }));
      try { const r = await V.api("/api/kindarks", { kind: k.kind }); kids.textContent = ""; r.forEach(a => kids.append(typeKind(a.id, { kind: k.kind, label: a.id, count: a.count }, true))); }
      catch (e) { loaded = false; kids.textContent = ""; kids.append(h("div", { class: "err more", text: e.message })); }
    }
  };
  node.addEventListener("click", () => node.toggle());
  return h("div", {}, node, kids);
}
async function revealType(ark, kind, i) {
  const a = V.typeEls[ark + "|"]; if (!a) return;
  await a.toggle(true);
  const k = V.typeEls[ark + "|" + kind]; if (!k) return;
  await k.toggle(true, i);
}
function buildTypes() {
  const t = $("#typetree"), r = $("#typeroot");
  if (!t.firstChild) { V.archives.forEach(a => t.append(typeArchive(a))); t.addEventListener("keydown", treeKeys); }
  if (!r.firstChild) { V.kinds.forEach(k => r.append(typeRoot(k))); r.addEventListener("keydown", treeKeys); }
}
async function runSearch(more) {
  const S = V.S, box = $("#results"), my = ++V.seq;
  if (!more) { box.textContent = ""; V.listCtx = []; V.searchTotal = 0; }
  const params = { q: S.q, kind: S.kind, grade: S.grade, anon: S.anon, ark: S.scope, limit: 200, offset: V.listCtx.length };
  box.append(h("div", { class: "loading", id: "sload", text: "Searching…" }));
  let r;
  try { r = await V.api("/api/search", params); } catch (e) { if (my === V.seq) { $("#sload")?.remove(); $("#q").classList.add("bad"); $("#sidecount").textContent = "invalid search"; box.append(h("p", { class: "err more", role: "alert", text: e.message })); } return; }
  $("#q").classList.remove("bad");
  if (my !== V.seq) return;
  $("#sload")?.remove();
  V.searchTotal = r.total;
  for (const x of r.hits) {
    V.listCtx.push({ ark: x.ark, i: x.i });
    box.append(resNode(x));
  }
  if (!r.total) box.append(h("p", { class: "muted more", text: "No entry matches. Try fewer words, a hash prefix, or clear the filters (Esc)." }));
  $("#sidecount").textContent = `${r.total.toLocaleString()} match${r.total === 1 ? "" : "es"}` + (r.total > V.listCtx.length ? ` · showing ${V.listCtx.length}` : "");
  box.querySelector(".more.btn")?.remove();
  if (r.total > V.listCtx.length) box.append(h("button", { class: "btn more", text: "Show more", onclick: () => runSearch(true) }));
  box.onkeydown = treeKeys;
  markSelected();
}

/* ---- apply: render the current hash --------------------------------------------------------------------------- */
let lastSearchKey = "";
V.apply = async function () {
  const S = V.S = readHash();
  $("#q").value = S.q; $("#kind").value = S.kind; $("#grade").value = S.grade; $("#anon").checked = !!S.anon; $("#scope").value = S.scope;
  const f = filtering(S);
  markStats();
  const tt = S.tree === "type" && !f, troot = tt && !S.ark;
  $("#results").hidden = !f; $("#tree").hidden = f || tt; $("#typetree").hidden = !tt || troot; $("#typeroot").hidden = !troot;
  const sw = $("#grouptype"); sw.setAttribute("aria-checked", S.tree === "type"); sw.disabled = f;
  if (tt) buildTypes();
  if (f) {
    const key = [S.q, S.kind, S.grade, S.anon, S.scope].join("|");
    if (key !== lastSearchKey) { lastSearchKey = key; runSearch(false); } else markSelected();
  } else { $("#q").classList.remove("bad"); lastSearchKey = ""; V.seq++; $("#sidecount").textContent = `${V.archives.length} sources`; }
  $("#mapview").hidden = !(S.view === "map" && S.i < 0);
  if (!(S.view === "map" && S.i < 0)) markHere(null);
  if (S.view === "map" && S.i < 0) { syncMap();  $("#entry").hidden = true; $("#welcome").hidden = true; document.title = "Size map · Split/Second Data Viewer"; V.showMap(); return; }
  if (S.ark && S.i >= 0) await showEntry(); else { $("#entry").hidden = true; $("#welcome").hidden = false; document.title = "Split/Second Data Viewer"; }
};

async function showEntry() {
  const S = V.S, my = ++V.eseq || (V.eseq = 1);
  $("#welcome").hidden = true; $("#entry").hidden = false;
  const panel = $("#panel");
  if (!V.meta || V.meta.ark !== S.ark || V.meta.i !== S.i) {
    panel.textContent = ""; panel.append(h("div", { class: "loading", text: "Loading…" }));
    try { V.meta = await V.api("/api/entry", { ark: S.ark, i: S.i }); } catch (e) {
      if (my !== V.eseq) return;
      V.meta = null; $("#etitle").textContent = `${S.ark} #${S.i}`; $("#chips").textContent = ""; panel.textContent = "";
      panel.append(h("p", { class: "err", text: "Cannot load this entry: " + e.message })); return;
    }
    if (my !== V.eseq) return;
  }
  const m = V.meta, rk = S.tree + "|" + S.ark + "|" + S.i;
  if (!filtering(S) && V.dirEls[S.ark + "|"] && rk !== V.rk) { V.rk = rk; await (S.tree === "type" ? revealType(S.ark, m.kind, S.i) : reveal(S.ark, m.name)); if (my !== V.eseq) return; }
  const base = m.name ? m.name.split("/").pop() : (m.hash || "entry");
  document.title = base + " · Split/Second Data Viewer";
  $("#etitle").textContent = m.name || (m.hash ? `Anonymous ${m.hash}` : base);
  const cr = $("#crumbs"); cr.textContent = ""; cr.classList.add("mapcrumbs");
  const toMap = (patch) => () => V.go(Object.assign({ view: "map", i: -1, grp: "", tab: "", off: 0, sel: "" }, patch));
  cr.append(h("button", { onclick: toMap({ ark: "" }) }, "All archives"), ...V.pathCrumbs(m.ark, toMap, false), " › ",
    ...(S.tree === "type" && !filtering(S) ? [h("button", { class: "badge kc", style: V.kindStyle(m.kind), title: "Show this type in the tree", onclick: () => revealType(m.ark, m.kind, m.i).then(markSelected), text: m.kind }), " › "] : []), h("b", { text: `#${m.i}` }));
  const chips = $("#chips"); chips.textContent = "";
  chips.append(h("span", { class: "chip kc", style: V.kindStyle(m.kind), text: m.kind }), h("span", { class: "chip", text: fmtSize(m.size) }), h("span", { class: "chip", text: m.method }));
  if (m.hash) chips.append(h("button", { class: "chip", title: "Copy hash", onclick: () => V.copy(m.hash), text: m.hash }));
  chips.append(m.name ? h("span", { class: "chip good", text: m.grade ? "name grade " + m.grade : "name known" }) : h("span", { class: "chip anon", text: "anonymous" }));
  const hasPrev = V.neighbour(-1), hasNext = V.neighbour(1);
  $("#prev").disabled = !hasPrev; $("#next").disabled = !hasNext;
  $("#tab-refs").textContent = "Refs";
  const tab = S.tab || (m.preview === "hex" ? "hex" : "preview");
  document.querySelectorAll(".tabs button").forEach(b => { b.setAttribute("aria-selected", b.dataset.tab === tab); b.tabIndex = b.dataset.tab === tab ? 0 : -1; });
  panel.setAttribute("aria-labelledby", "tab-" + tab);
  panel.classList.toggle("fill", tab === "hex" || (tab === "preview" && m.preview === "text"));
  markSelected();
  const token = ++V.rtoken;
  V.cleanup?.(); V.cleanup = null;
  panel.textContent = "";
  try {
    if (tab === "hex") await renderHex(panel, m, token);
    else if (tab === "info") renderInfo(panel, m);
    else if (tab === "refs") await renderRefs(panel, m, token);
    else await renderPreview(panel, m, token);
  } catch (e) { if (token === V.rtoken) panel.append(h("p", { class: "err", text: e.message })); }
}
V.rtoken = 0;
V.alive = t => t === V.rtoken;

async function renderPreview(panel, m, token) {
  const fn = V.previews[m.preview];
  if (!fn) {
    panel.append(h("div", { class: "card" }, h("p", { text: `No visual preview for type "${m.kind}". The hex view shows the bytes` + (m.fields?.length ? " with the decoded header fields highlighted." : ".") }),
      h("button", { class: "btn", onclick: () => V.go({ tab: "hex" }) }, "Open hex view")));
    if (m.suggestions) renderSuggestions(panel, m);
    refsStrip(panel, m, token);
    return;
  }
  panel.append(h("div", { class: "loading", id: "pload", text: "Decoding…" }));
  const holder = h("div", { class: "fillbox" });
  try { await fn(holder, m, token); } catch (e) {
    if (!V.alive(token)) return;
    $("#pload")?.remove();
    panel.append(h("div", { class: "card" }, h("p", { class: "err", text: "No preview: " + e.message }), h("button", { class: "btn", onclick: () => V.go({ tab: "hex" }) }, "Open hex view")));
    if (m.suggestions) renderSuggestions(panel, m);
    return;
  }
  if (!V.alive(token)) return;
  $("#pload")?.remove();
  panel.append(holder);
  if (m.suggestions) renderSuggestions(panel, m);
  refsStrip(panel, m, token);
}
function renderSuggestions(panel, m) {
  panel.append(h("div", { class: "card" }, h("h3", { text: "Anonymous entry: clues" }), h("ul", {}, m.suggestions.map(s => h("li", { text: s })))));
}

/* ---- info ---------------------------------------------------------------------------------------------------- */
function renderInfo(panel, m) {
  const rows = [["Archive", m.ark], ["Index", "#" + m.i], ["Name", m.name || "(anonymous)"], ["Hash", m.hash || "-"], ["Type (signature)", m.kind],
    ["Size", `${m.size.toLocaleString()} bytes (${fmtSize(m.size)})`], ["Stored", `${m.stored.toLocaleString()} bytes, ${m.method}`]];
  if (m.offset_in_archive != null) rows.push(["Offset in archive", "0x" + m.offset_in_archive.toString(16)]);
  if (m.grade) rows.push(["Name grade", `${m.grade}: ${m.grade_text || ""}`], ["Name group", m.group || "-"], ["Name method", m.name_method || "-"]);
  panel.append(h("div", { class: "card" }, h("dl", { class: "kv" }, rows.flatMap(([k, v]) => [h("dt", { text: k }), h("dd", { text: v, title: "Click to copy", style: "cursor:copy", onclick: () => V.copy(String(v)) })]))));
  const acts = h("div", { class: "tool" },
    h("a", { class: "btn", href: `/api/raw?${new URLSearchParams({ ark: m.ark, i: m.i, all: 1 })}`, download: (m.name || m.hash || "entry").split("/").pop() }, "Download decoded bytes"),
    h("button", { class: "btn", onclick: () => V.copy(location.href) }, "Copy link to this view"));
  panel.append(acts);
  if (m.also?.length) panel.append(h("div", { class: "card" }, h("h3", { text: "Same hash elsewhere" }),
    h("ul", {}, m.also.map(a => h("li", {}, h("a", { href: V.href({ ark: a.ark, i: a.i }), text: `${a.ark} #${a.i}${a.name ? " " + a.name : ""}` }))))));
  if (m.suggestions) renderSuggestions(panel, m);
  if (m.fields?.length) {
    const t = V.table([{ h: "Offset", num: 1 }, { h: "Bytes", num: 1 }, { h: "Field" }, { h: "Value", grow: 1 }],
      m.fields.map(f => ["0x" + f.off.toString(16), String(f.len), f.label, h("span", { class: "fvrow" }, fieldCell(f, m), f.link ? h("a", { class: "fvlink", href: V.href({ ark: f.link.ark, i: f.link.i }), title: `entry with this hash${f.link.n > 1 ? " (+" + (f.link.n - 1) + " more)" : ""}`, onclick: e => e.stopPropagation(), text: "open entry" }) : null)]),
      k => { const f = m.fields[k]; return { class: "click", onclick: () => V.go({ tab: "hex", off: Math.floor(f.off / PAGE) * PAGE, sel: `${f.off}-${f.off + f.len}` }) }; });
    panel.append(h("div", { class: "card" }, h("h3", { text: "Decoded fields" }), t));
  }
}
const fieldValue = f => f.t === "magic4" || f.t === "str" ? `'${f.value}'` : f.t === "hash" || f.t === "flags" ? "0x" + hex(f.value, f.len * 2) : String(f.value);
/* value of a decoded field in the forms its declared type allows: primary text, then grey secondary forms that copy on click */
function fieldCell(f, m) {
  const w = f.len * 2, forms = [];
  const hx = v => "0x" + hex(v, w);
  const ascii = typeof f.value === "string" ? [...f.value].reduce((acc, c, k) => acc + c.charCodeAt(0) * 2 ** (8 * k), 0) : 0;
  let main;
  switch (f.t) {
    case "magic4": main = `'${f.value}'`; forms.push(hx(ascii)); break;
    case "str": main = `'${f.value}'`; break;
    case "f32": main = String(f.value); forms.push("0x" + hex(f.raw, 8)); break;
    case "hash": main = hx(f.value); forms.push(String(f.value)); break;
    case "flags": main = hx(f.value); forms.push(String(f.value), "0b" + f.value.toString(2).padStart(w * 2, "0")); break;
    case "size": main = `${f.value.toLocaleString()} B`; forms.push(hx(f.value)); if (f.value >= 1024) forms.push(fmtSize(f.value)); break;
    case "offset": main = hx(f.value); forms.push(String(f.value)); break;
    default: main = typeof f.value === "number" ? String(f.value) : String(f.value); if (typeof f.value === "number") forms.push(hx(f.value));
  }
  const copyBtn = (t, cls) => h("button", { class: "form " + cls, title: "Copy", onclick: e => { e.stopPropagation(); V.copy(t); }, text: t });
  const first = f.t === "offset" ? h("a", { href: V.href({ ark: m.ark, i: m.i, tab: "hex", off: Math.floor(f.value / PAGE) * PAGE, sel: `${f.value}-${f.value + 1}` }), onclick: e => e.stopPropagation(), text: main }) : copyBtn(main, "main");
  return h("span", { class: "fv" }, first, ...forms.map(t => copyBtn(t, "alt")));
}

/* ---- references ---------------------------------------------------------------------------------------------- */
const refCache = new Map();
async function loadRefs(m, token) {
  const key = m.ark + "|" + m.i;
  for (let t = 0; t < 60; t++) {
    if (refCache.has(key)) return refCache.get(key);
    const r = await V.api("/api/refs", { ark: m.ark, i: m.i });
    if (r.ready) { refCache.set(key, r); return r; }
    if (token != null && !V.alive(token)) return null;
    await new Promise(res => setTimeout(res, 2000));
  }
  return null;
}
function refItem(x, showVia) {
  const via = [x.n > 1 ? `× ${x.n}` : "", showVia && x.via ? x.via : ""].filter(Boolean).join(" · ");
  return h("li", { class: "ref" }, h("span", { class: "badge kc", style: V.kindStyle(x.kind), text: x.kind }),
    h("a", { href: V.href({ ark: x.ark, i: x.i }), title: `${x.ark} #${x.i}`, text: x.name ? x.name.split("/").pop() : x.hash }),
    h("small", { class: "sub", text: (x.name && x.name.includes("/") ? x.name.slice(0, x.name.lastIndexOf("/")) + " · " : "") + (x.ark !== V.S.ark ? x.ark + " · " : "") + via }));
}
function refGroup(title, rows, total, showVia) {
  const g = {};
  rows.forEach(x => (g[x.label] = g[x.label] || []).push(x));
  return h("div", { class: "card" }, h("h3", { text: `${title} (${total.toLocaleString()})` }),
    ...Object.entries(g).map(([label, xs]) => h("div", {}, h("div", { class: "muted reflabel", text: `${label} (${xs.length})` }), h("ul", { class: "reflist" }, xs.map(x => refItem(x, showVia))))),
    total > rows.length ? h("p", { class: "muted", text: `Showing ${rows.length.toLocaleString()} of ${total.toLocaleString()}.` }) : null);
}
function famLinks(m) {
  const me = V.archives.find(a => a.id === m.ark);
  const fam = me?.fam ? V.archives.filter(a => a.fam === me.fam && a.id !== m.ark) : [];
  return fam.length ? h("p", { class: "muted" }, "Same level by file name: ", fam.flatMap(a => [h("a", { href: V.href({ view: "map", ark: a.id }), text: a.id.split("/").pop() }), " "])) : null;
}
V.famLinks = famLinks;
async function renderRefs(panel, m, token) {
  panel.append(h("div", { class: "loading", id: "rload", text: "Reading the reference index…" }));
  const r = await loadRefs(m, token);
  if (!V.alive(token)) return;
  $("#rload")?.remove();
  if (!r) { panel.append(h("p", { class: "err", text: "The reference index is not ready." })); return; }
  setRefsTab(r);
  if (!r.out.length && !r.inn.length && !r.also.length) panel.append(h("div", { class: "card" }, h("p", { class: "muted", text: "No decoded reference leaves or reaches this entry. Relations that exist in the format but are not decoded are listed in docs/50 § Relations." }), famLinks(m)));
  else {
    if (r.out.length) panel.append(refGroup("References from this entry", r.out, r.out_total, true));
    if (r.inn.length) panel.append(refGroup("Referenced by", r.inn, r.in_total, true));
    if (r.also.length) panel.append(h("div", { class: "card" }, h("h3", { text: `Same hash in other archives (${r.also_total})` }), h("ul", { class: "reflist" }, r.also.map(x => refItem(Object.assign({ n: 1 }, x), false)))));
    const f = famLinks(m); if (f) panel.append(h("div", { class: "card" }, f));
  }
  panel.append(h("p", { class: "muted" }, "Coverage of each relation (resolved / total) is on the home page; links are plain URLs and can be copied or opened in a new tab."));
}
function setRefsTab(r) {
  const n = r.out_total + r.in_total + r.also_total;
  $("#tab-refs").textContent = n ? `Refs ${n.toLocaleString()}` : "Refs";
}
/* compact list under a preview: first links in both directions */
async function refsStrip(panel, m, token) {
  const r = await loadRefs(m, token).catch(() => null);
  if (!r || !V.alive(token)) return;
  setRefsTab(r);
  const rows = [...r.out.map(x => [x, "→"]), ...r.inn.map(x => [x, "←"]), ...r.also.map(x => [Object.assign({ n: 1, label: "same hash", via: "" }, x), "="])];
  if (!rows.length) return;
  const seen = new Set(), pick = [];
  for (const [x, d] of rows) { const k = x.rel + d; if (!seen.has(k)) { seen.add(k); pick.push([x, d]); } }
  panel.append(h("div", { class: "card refstrip" }, h("h3", { text: "Linked entries" }),
    h("ul", { class: "reflist" }, pick.slice(0, 6).map(([x, d]) => { const li = refItem(x, true); li.prepend(h("span", { class: "muted dir", text: d + " " + x.label })); return li; })),
    h("a", { href: V.href({ ark: m.ark, i: m.i, tab: "refs" }), text: `All ${(r.out_total + r.in_total + r.also_total).toLocaleString()} references` })));
}

/* ---- hex ----------------------------------------------------------------------------------------------------- */
async function renderHex(panel, m, token) {
  const S = V.S, total = m.size;
  let off = Math.max(0, Math.min(S.off - (S.off % 16), Math.max(0, total - 1)));
  const sel = S.sel ? S.sel.split("-").map(Number) : null;
  if (sel && (sel[0] < off || sel[0] >= off + PAGE)) off = sel[0] - (sel[0] % PAGE);
  const len = Math.min(PAGE, total - off);
  const fields = (m.fields || []).map((f, k) => Object.assign({ c: k % 6 }, f));
  const tool = h("div", { class: "tool" });
  const goInput = h("input", { type: "text", id: "goto", size: "12", placeholder: "offset (0x…)", "aria-label": "Go to offset" });
  const jump = () => {
    const v = goInput.value.trim(); if (!v) return;
    const n = v.toLowerCase().startsWith("0x") ? parseInt(v, 16) : /^[0-9]+$/.test(v) ? parseInt(v, 10) : parseInt(v, 16);
    if (!Number.isFinite(n) || n < 0 || n >= Math.max(total, 1)) { toast("Offset out of range"); return; }
    V.go({ off: n - (n % PAGE), sel: `${n}-${n + 1}` });
  };
  goInput.addEventListener("keydown", e => { if (e.key === "Enter") jump(); e.stopPropagation(); });
  const pageBtn = (label, to, dis) => h("button", { class: "btn", disabled: dis, "aria-label": label, onclick: () => V.go({ off: to, sel: "" }) }, label);
  tool.append(pageBtn("«", 0, off === 0), pageBtn("‹", Math.max(0, off - PAGE), off === 0), h("span", { class: "muted", text: `0x${hex(off)} – 0x${hex(off + len)} of 0x${hex(total)}` }),
    pageBtn("›", off + PAGE, off + PAGE >= total), pageBtn("»", total - ((total - 1) % PAGE) - 1, off + PAGE >= total), goInput, h("button", { class: "btn", onclick: jump }, "Go"));
  panel.append(tool);
  if (total === 0) { panel.append(h("p", { class: "muted", text: "Empty entry." })); return; }
  panel.append(h("div", { class: "loading", id: "hload", text: "Reading…" }));
  const buf = new Uint8Array(await V.api("/api/raw", { ark: m.ark, i: m.i, off, len }, "buf"));
  if (!V.alive(token)) return;
  $("#hload")?.remove();
  const fmap = new Int16Array(buf.length).fill(-1), gmap = new Int16Array(buf.length).fill(-1), groups = m.groups || [];
  groups.forEach((g, k) => { for (let j = Math.max(g.off, off); j < Math.min(g.off + g.len, off + buf.length); j++) gmap[j - off] = k; });
  fields.forEach((f, k) => { for (let j = Math.max(f.off, off); j < Math.min(f.off + f.len, off + buf.length); j++) fmap[j - off] = k; });
  const tbl = h("table", { class: "hex", "aria-label": "Hexadecimal dump" }), body = h("tbody");
  for (let r = 0; r < buf.length; r += 16) {
    const tr = h("tr", {}, h("td", { class: "off", text: hex(off + r) }));
    for (let c = 0; c < 16; c++) {
      if (c === 8) tr.append(h("td", { class: "gap" }));
      const j = r + c;
      tr.append(j < buf.length ? h("td", { class: "b" + (buf[j] === 0 ? " z" : "") + (fmap[j] >= 0 ? " f" + fields[fmap[j]].c : "") + (gmap[j] >= 0 ? " g" + (gmap[j] & 1) + (groups[gmap[j]].off === off + j ? " gs" : "") : ""), "data-o": off + j, text: hex(buf[j], 2) }) : h("td"));
    }
    let asc = "";
    for (let c = 0; c < 16 && r + c < buf.length; c++) { const v = buf[r + c]; asc += v >= 32 && v < 127 ? String.fromCharCode(v) : "."; }
    tr.append(h("td", { class: "asc" }, ...[...asc].map((ch, c) => h("span", { class: "a" + (buf[r + c] === 0 ? " z" : "") + (fmap[r + c] >= 0 ? " f" + fields[fmap[r + c]].c : ""), "data-o": off + r + c, text: ch }))));
    tr.append(h("td", { class: "marg" }, ...fields.map((f, k) => [f, k]).filter(([f]) => f.off >= off + r && f.off < off + r + 16).map(([f, k]) =>
      h("span", { class: "mf f" + f.c, "data-k": k, title: `0x${f.off.toString(16)}, ${f.len} bytes`, text: `${f.label} · ${f.t || "raw"} = ${fieldValue(f)}` }))));
    body.append(tr);
  }
  tbl.append(body);
  const wrap = h("div", { class: "hexwrap", tabindex: "0", role: "group", "aria-label": "Hexadecimal dump: arrow keys move the byte cursor, Shift extends, Home and End jump in the row, Ctrl+Home and Ctrl+End to the file ends, Escape clears" }, tbl);
  const DEFS = [["off", "Offset", 150], ["len", "Size", 70], ["u8", "u8", 52], ["i8", "i8", 52, 1], ["u16", "u16", 64], ["i16", "i16", 64, 1], ["u32", "u32", 104], ["i32", "i32", 104, 1], ["f32", "f32", 92], ["chr", "ASCII", 56, 1]];
  const vals = {}, selRow = h("div", { class: "selrow" }), selField = h("div", { class: "selfield muted" });
  DEFS.forEach(([k, label, w, sec]) => { const v = h("span", { class: "val" }); vals[k] = v; selRow.append(h("div", { class: "sc" + (sec ? " sec" : ""), style: `width:${w}px` }, h("small", { text: label }), v)); });
  const selAct = h("div", { class: "selact" });
  const info = h("div", { class: "selinfo", "aria-live": "polite" }, h("div", { class: "selvals" }, selRow, selField), selAct);
  panel.append(wrap);
  // legend: the fields that touch this page
  const here = fields.filter(f => f.off < off + buf.length && f.off + f.len > off);
  if (here.length) {
    const lg = h("div", { class: "legend", role: "group", "aria-label": "Decoded fields on this page" });
    here.slice(0, 60).forEach(f => lg.append(h("button", { class: "f" + f.c, title: `0x${f.off.toString(16)}, ${f.len} bytes`, onclick: () => setSel(f.off, f.off + f.len, true) }, `${f.label} = ${fieldValue(f)}`)));
    if (here.length > 60) lg.append(h("span", { class: "muted", text: `+${here.length - 60} more in the Info tab` }));
    panel.append(lg);
  } else if (m.fields?.length) panel.append(h("p", { class: "muted", text: `${m.fields.length} decoded fields are on other pages (Info tab).` }));
  const grpInfo = h("div", { class: "grpinfo muted", "aria-live": "polite" });
  panel.insertBefore(grpInfo, wrap);
  panel.append(info);
  if (wrap.scrollWidth > wrap.clientWidth + 1) wrap.classList.add("autohide");
  const cells = new Map(); wrap.querySelectorAll("[data-o]").forEach(e => { const o = +e.dataset.o; (cells.get(o) || cells.set(o, []).get(o)).push(e); });
  let a = -1, b = -1, anchor = -1;
  const f32s = v => !Number.isFinite(v) ? String(v) : v === 0 ? "0" : Math.abs(v) < 1e-4 || Math.abs(v) >= 1e7 ? v.toExponential(2) : String(+v.toPrecision(5));
  const asc = x => x >= 32 && x < 127 ? String.fromCharCode(x) : ".";
  function paint() {
    wrap.querySelectorAll(".sel").forEach(e => e.classList.remove("sel"));
    selAct.textContent = "";
    if (a < 0) {
      for (const k in vals) { vals[k].textContent = "–"; vals[k].title = ""; }
      selField.textContent = "Click a byte, or Tab to the dump and use the arrow keys (Shift extends, Esc clears).";
      return;
    }
    for (let o = a; o < b; o++) cells.get(o)?.forEach(e => e.classList.add("sel"));
    const s = a - off, n = Math.min(b, off + buf.length) - a, sl = buf.subarray(s, s + n);
    const dv = new DataView(buf.buffer, buf.byteOffset + s, Math.min(4, buf.length - s));
    const rd = (min, fn) => dv.byteLength >= min ? String(fn()) : "–";
    const set = (k, v, full) => { vals[k].textContent = v; vals[k].title = full || v; };
    set("off", `0x${hex(a, 8)} · ${a}`); set("len", `${b - a} B`);
    set("u8", rd(1, () => dv.getUint8(0))); set("i8", rd(1, () => dv.getInt8(0)));
    set("u16", rd(2, () => dv.getUint16(0, true))); set("i16", rd(2, () => dv.getInt16(0, true)));
    set("u32", rd(4, () => dv.getUint32(0, true)), rd(4, () => "0x" + hex(dv.getUint32(0, true)))); set("i32", rd(4, () => dv.getInt32(0, true)));
    set("f32", rd(4, () => f32s(dv.getFloat32(0, true))), rd(4, () => dv.getFloat32(0, true))); set("chr", n ? asc(sl[0]) : "–");
    selRow.title = DEFS.map(([k, l]) => `${l} ${vals[k].title}`).join(" · ");
    const f = fields.find(x => a >= x.off && a < x.off + x.len);
    selField.textContent = f ? `${f.label} · ${f.t || "raw"} = ${fieldValue(f)} (0x${f.off.toString(16)}, ${f.len} B)` : "";
    selAct.append(h("button", { class: "btn", title: "Copy the selected bytes as hex", onclick: () => V.copy([...sl].map(x => hex(x, 2)).join(" ")) }, "Hex"),
      h("button", { class: "btn", title: "Copy the selected bytes as text", onclick: () => V.copy([...sl].map(asc).join("")) }, "Text"),
      h("button", { class: "btn", title: "Copy the link to this selection", onclick: () => V.copy(location.href) }, "Link"));
  }
  function setSel(x, y, scroll, push = true) {
    a = x; b = y; paint();
    if (scroll) cells.get(x)?.[0]?.scrollIntoView({ block: "center" });
    history.replaceState(null, "", writeHash(Object.assign({}, V.S, { sel: `${x}-${y}`, off })));
    V.S.sel = `${x}-${y}`;
  }
  /* cross highlight: a byte lights its field and the margin label, a label lights its bytes; the group under the pointer is titled above the dump */
  const hl = (k, on) => {
    wrap.querySelectorAll(".hl").forEach(e => e.classList.remove("hl"));
    if (!on || k < 0) return;
    const f = fields[k];
    for (let o = f.off; o < f.off + f.len; o++) cells.get(o)?.forEach(e => e.classList.add("hl"));
    wrap.querySelectorAll(`.mf[data-k="${k}"]`).forEach(e => e.classList.add("hl"));
  };
  const grpTitle = o => {
    const g = groups.findIndex(x => o >= x.off && o < x.off + x.len);
    grpInfo.textContent = g < 0 ? (groups.length ? `${groups.length} group${groups.length === 1 ? "" : "s"}: n / p to step` : "") : `${groups[g].title} · 0x${groups[g].off.toString(16)}–0x${(groups[g].off + groups[g].len).toString(16)} (n / p: next, previous)`;
    return g;
  };
  wrap.addEventListener("pointerover", e => {
    const mf = e.target.closest(".mf"), t = e.target.closest("[data-o]");
    if (mf) hl(+mf.dataset.k, true);
    else if (t) { const o = +t.dataset.o; hl(fmap[o - off] ?? -1, true); grpTitle(o); } else hl(-1, false);
  });
  wrap.addEventListener("pointerleave", () => hl(-1, false));
  if (groups.length) {
    const cur = () => Math.max(0, groups.findIndex(x => V.S.sel && +V.S.sel.split("-")[0] >= x.off && +V.S.sel.split("-")[0] < x.off + x.len));
    V.groupStep = d => { const k = Math.max(0, Math.min(groups.length - 1, (V.S.sel ? cur() : d > 0 ? -1 : groups.length) + d)); V.go({ off: groups[k].off - (groups[k].off % PAGE), sel: `${groups[k].off}-${groups[k].off + 4}` }, true); };
    grpTitle(sel ? sel[0] : -1);
  } else V.groupStep = null;
  const narrow = () => matchMedia("(max-width: 800px)").matches, shown = () => narrow() ? document.body.classList.contains("showmarg") : !document.body.classList.contains("nomarg");
  const margin = h("button", { class: "btn", "aria-pressed": shown(), onclick: e => { document.body.classList.toggle(narrow() ? "showmarg" : "nomarg"); e.currentTarget.setAttribute("aria-pressed", shown()); } }, "Field labels");
  tool.append(margin);
  let dragging = false, cursor = -1;
  wrap.addEventListener("pointerdown", e => {
    const t = e.target.closest("[data-o]"); if (!t) return;
    const o = +t.dataset.o; cursor = o;
    if (e.shiftKey && anchor >= 0) setSel(Math.min(anchor, o), Math.max(anchor, o) + 1); else { anchor = o; setSel(o, o + 1); dragging = true; }
  });
  /* keyboard: the dump is a tab stop; arrows move the byte cursor, Shift extends inside the page, other pages are loaded without losing the cursor */
  const rowH = () => body.firstChild?.offsetHeight || 19;
  const move = (to, extend) => {
    to = Math.max(0, Math.min(total - 1, to));
    if (to < off || to >= off + buf.length) {
      if (!extend) { V.refocusHex = true; V.go({ off: to - (to % PAGE), sel: `${to}-${to + 1}` }, true); return; }
      to = Math.max(off, Math.min(off + buf.length - 1, to));
    }
    if (extend) { if (anchor < 0) anchor = to; cursor = to; setSel(Math.min(anchor, to), Math.max(anchor, to) + 1); } else { anchor = cursor = to; setSel(to, to + 1); }
    cells.get(to)?.[0]?.scrollIntoView({ block: "nearest", inline: "nearest" });
  };
  wrap.addEventListener("keydown", e => {
    if (e.altKey || e.metaKey) return;
    const k = e.key;
    if ((k === "Escape" || k === "Enter") && a >= 0) {
      e.preventDefault(); e.stopPropagation(); a = b = anchor = cursor = -1; paint();
      history.replaceState(null, "", writeHash(Object.assign({}, V.S, { sel: "" }))); V.S.sel = ""; return;
    }
    const c = cursor >= 0 ? cursor : a >= 0 ? a : off, page = Math.max(1, Math.floor(wrap.clientHeight / rowH()) - 1) * 16;
    let to = null;
    if (k === "ArrowLeft") to = c - 1; else if (k === "ArrowRight") to = c + 1; else if (k === "ArrowUp") to = c - 16; else if (k === "ArrowDown") to = c + 16;
    else if (k === "PageUp") to = c - page; else if (k === "PageDown") to = c + page;
    else if (k === "Home") to = e.ctrlKey ? 0 : c - (c % 16); else if (k === "End") to = e.ctrlKey ? total - 1 : c - (c % 16) + 15;
    if (to == null) return;
    e.preventDefault(); e.stopPropagation();
    if (a < 0 && !e.shiftKey && !["Home", "End"].includes(k) && !["PageUp", "PageDown"].includes(k)) to = c;
    move(to, e.shiftKey);
  });
  wrap.addEventListener("pointerover", e => { if (!dragging) return; const t = e.target.closest("[data-o]"); if (t) { const o = +t.dataset.o; setSel(Math.min(anchor, o), Math.max(anchor, o) + 1); } });
  const stop = () => { dragging = false; };
  window.addEventListener("pointerup", stop);
  V.cleanup = () => window.removeEventListener("pointerup", stop);
  if (sel) { anchor = cursor = sel[0]; setSel(sel[0], Math.max(sel[1], sel[0] + 1), true); } else paint();
  if (V.refocusHex) { V.refocusHex = false; wrap.focus({ preventScroll: true }); }
}

/* ---- ui wiring ----------------------------------------------------------------------------------------------- */
V.neighbour = function (d) {
  const S = V.S;
  if (V.listCtx.length && filtering(S)) { const k = V.listCtx.findIndex(x => x.ark === S.ark && x.i === S.i); const n = V.listCtx[k + d]; return k >= 0 && n ? n : null; }
  const a = V.archives.find(x => x.id === S.ark); const i = S.i + d;
  return a && i >= 0 && i < a.entries ? { ark: S.ark, i } : null;
};
V.step = function (d) { const n = V.neighbour(d); if (n) V.go({ ark: n.ark, i: n.i, off: 0, sel: "" }); };

function wireUi() {
  let t;
  $("#q").placeholder = "Search: text, *glob* or /regex/  ( / )"; $("#q").title = V.MATCH_HINT;
  const fromForm = (replace = true) => V.go({ q: $("#q").value.trim(), kind: $("#kind").value, grade: $("#grade").value, anon: $("#anon").checked ? "1" : "", scope: $("#scope").value }, replace);
  $("#q").addEventListener("input", () => { clearTimeout(t); t = setTimeout(() => fromForm(true), 220); });
  ["kind", "grade", "anon", "scope"].forEach(id => $("#" + id).addEventListener("change", () => fromForm(false)));
  $("#searchform").addEventListener("submit", e => { e.preventDefault(); fromForm(false); });
  document.querySelectorAll(".tabs button").forEach(b => b.addEventListener("click", () => V.go({ tab: b.dataset.tab })));
  $(".tabs").addEventListener("keydown", e => {
    const bs = [...document.querySelectorAll(".tabs button")], k = bs.indexOf(document.activeElement);
    if (k < 0 || !["ArrowLeft", "ArrowRight"].includes(e.key)) return;
    const n = bs[(k + (e.key === "ArrowRight" ? 1 : bs.length - 1)) % bs.length]; n.focus(); n.click();
  });
  $("#prev").addEventListener("click", () => V.step(-1)); $("#next").addEventListener("click", () => V.step(1));
  $("#grouptype").addEventListener("click", () => V.go({ tree: V.S.tree === "type" ? "" : "type" }));
  $("#theme").addEventListener("click", toggleTheme);
  $("#mapbtn").addEventListener("click", () => V.go({ view: "map", i: -1, grp: "" }));
  $("#help").addEventListener("click", () => $("#helpdlg").showModal());
  $("#menu").addEventListener("click", () => { const o = document.body.classList.toggle("menu-open"); $("#menu").setAttribute("aria-expanded", o); });
  $("#main").addEventListener("click", () => document.body.classList.remove("menu-open"));
  document.addEventListener("keydown", e => {
    const tag = (e.target.tagName || "").toLowerCase();
    if (e.key === "Escape") { if ($("#helpdlg").open) return; if (tag === "input") { $("#q").blur(); } else if (V.S.q) V.go({ q: "" }, true); return; }
    if (tag === "input" || tag === "select" || tag === "textarea" || e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === "/") { e.preventDefault(); $("#q").focus(); $("#q").select(); }
    else if (e.key === "j" || (e.key === "ArrowRight" && e.target === document.body)) V.step(1);
    else if (e.key === "k" || (e.key === "ArrowLeft" && e.target === document.body)) V.step(-1);
    else if (e.key === "1") V.go({ tab: "preview" }); else if (e.key === "2") V.go({ tab: "hex" }); else if (e.key === "3") V.go({ tab: "info" }); else if (e.key === "4") V.go({ tab: "refs" });
    else if (e.key === "t") toggleTheme();
    else if (e.key === "m") V.go({ view: "map", i: -1, grp: "" });
    else if (e.key === "?") $("#helpdlg").showModal();
    else if ((e.key === "n" || e.key === "p") && V.S.tab === "hex" && V.groupStep) V.groupStep(e.key === "n" ? 1 : -1);
    else if (e.key === "g" && V.S.tab === "hex") { e.preventDefault(); $("#goto")?.focus(); }
    else if (e.key === "[" && V.S.tab === "hex") V.go({ off: Math.max(0, V.S.off - PAGE), sel: "" });
    else if (e.key === "]" && V.S.tab === "hex" && V.meta && V.S.off + PAGE < V.meta.size) V.go({ off: V.S.off + PAGE, sel: "" });
  });
}

function initTheme() {
  let t = null;
  try { t = localStorage.getItem("ssv-theme"); } catch (e) { /* storage blocked */ }
  t = new URLSearchParams(location.search).get("theme") || t;
  if (t) document.documentElement.dataset.theme = t;
}
function toggleTheme() {
  const dark = document.documentElement.dataset.theme ? document.documentElement.dataset.theme === "dark" : matchMedia("(prefers-color-scheme: dark)").matches;
  const t = dark ? "light" : "dark";
  document.documentElement.dataset.theme = t;
  try { localStorage.setItem("ssv-theme", t); } catch (e) { /* storage blocked */ }
  V.onTheme?.();
}
