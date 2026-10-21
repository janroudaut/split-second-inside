"use strict";
/* Click a mermaid diagram to open it full screen: wheel / pinch zoom, drag to pan, minimap, keyboard (+ - 0 m arrows Esc). */
(() => {
  const MAX_SCALE = 6;
  let ui = null;

  const el = (tag, attrs, ...kids) => {
    const e = Object.assign(document.createElement(tag), attrs || {});
    e.append(...kids);
    return e;
  };

  const naturalSize = svg => {
    const vb = svg.viewBox.baseVal;
    if (vb && vb.width) return { w: vb.width, h: vb.height };
    const r = svg.getBoundingClientRect();
    return { w: r.width || 800, h: r.height || 600 };
  };

  const prepare = (svg, w, h) => {
    const c = svg.cloneNode(true);
    c.removeAttribute("style");
    c.setAttribute("width", w);
    c.setAttribute("height", h);
    c.style.maxWidth = "none";
    c.style.display = "block";
    return c;
  };

  const open = (svg, opener) => {
    if (ui) return;
    const { w, h } = naturalSize(svg);
    const st = { k: 1, x: 0, y: 0, fit: 1 };

    const world = el("div", { className: "mz-world" });
    world.style.width = w + "px";
    world.style.height = h + "px";
    world.append(prepare(svg, w, h));
    const stage = el("div", { className: "mz-stage" }, world);

    const pct = el("span", { className: "mz-pct", ariaLive: "polite" });
    const btn = (label, title, fn) => el("button", { type: "button", className: "mz-btn", textContent: label, title, ariaLabel: title, onclick: fn });
    const bar = el("div", { className: "mz-bar" },
      btn("−", "Zoom out (-)", () => zoomBy(1 / 1.35)), pct, btn("+", "Zoom in (+)", () => zoomBy(1.35)),
      btn("Fit", "Fit to window (0)", () => fit(false)), btn("1:1", "Actual size", () => zoomTo(1)),
      btn("Map", "Toggle minimap (m)", () => toggleMap()), btn("×", "Close (Esc)", close));

    const mini = el("div", { className: "mz-mini", hidden: true });
    const view = el("div", { className: "mz-view" });
    const miniWorld = el("div", { className: "mz-miniworld" }, prepare(svg, w, h), view);
    mini.append(miniWorld);
    const hint = el("div", { className: "mz-hint", textContent: "Drag to pan · wheel or pinch to zoom · double-click to fit · Esc to close" });
    const root = el("div", { className: "mz", role: "dialog", ariaModal: "true", ariaLabel: "Diagram, zoomable", tabIndex: -1 }, stage, bar, mini, hint);
    document.body.append(root);
    document.documentElement.classList.add("mz-open");
    root.focus();
    ui = { root, opener };

    let mapOn = true, mapScale = 1;
    const vw = () => stage.clientWidth, vh = () => stage.clientHeight;
    const clampPos = () => {
      const sw = w * st.k, sh = h * st.k, m = 80;
      st.x = sw <= vw() ? (vw() - sw) / 2 : Math.min(m, Math.max(vw() - sw - m, st.x));
      st.y = sh <= vh() ? (vh() - sh) / 2 : Math.min(m, Math.max(vh() - sh - m, st.y));
    };
    const apply = () => {
      clampPos();
      world.style.transform = `translate(${st.x}px, ${st.y}px) scale(${st.k})`;
      pct.textContent = Math.round(st.k * 100) + "%";
      const big = w * st.k > vw() + 1 || h * st.k > vh() + 1;
      mini.hidden = !(mapOn && big);
      if (!mini.hidden) {
        const bw = mini.clientWidth, s = bw / w;
        mapScale = s;
        miniWorld.style.width = w * s + "px";
        miniWorld.style.height = h * s + "px";
        miniWorld.firstChild.style.transform = `scale(${s})`;
        miniWorld.firstChild.style.transformOrigin = "0 0";
        const x0 = Math.max(0, -st.x / st.k), y0 = Math.max(0, -st.y / st.k);
        const x1 = Math.min(w, (vw() - st.x) / st.k), y1 = Math.min(h, (vh() - st.y) / st.k);
        Object.assign(view.style, { left: x0 * s + "px", top: y0 * s + "px", width: Math.max(2, (x1 - x0) * s) + "px", height: Math.max(2, (y1 - y0) * s) + "px" });
      }
    };
    const zoomAt = (k, cx, cy) => {
      const nk = Math.min(MAX_SCALE, Math.max(st.fit * 0.5, k));
      st.x = cx - (cx - st.x) * (nk / st.k);
      st.y = cy - (cy - st.y) * (nk / st.k);
      st.k = nk;
      apply();
    };
    const zoomBy = f => zoomAt(st.k * f, vw() / 2, vh() / 2);
    const zoomTo = k => zoomAt(k, vw() / 2, vh() / 2);
    const fit = (readable = false) => {
      st.fit = Math.min(vw() / w, vh() / h, 1.5) * 0.94;
      const wide = Math.min(vw() / w, 1.5) * 0.94;
      st.k = readable ? Math.max(st.fit, Math.min(wide, 0.6)) : st.fit;
      st.x = 0;
      st.y = h * st.k > vh() ? 24 : 0;
      apply();
    };
    const toggleMap = () => { mapOn = !mapOn; apply(); };
    const centerOn = (px, py) => { st.x = vw() / 2 - px * st.k; st.y = vh() / 2 - py * st.k; apply(); };

    stage.addEventListener("wheel", e => {
      e.preventDefault();
      const r = stage.getBoundingClientRect();
      zoomAt(st.k * Math.exp(-e.deltaY * (e.ctrlKey ? 0.01 : 0.0018)), e.clientX - r.left, e.clientY - r.top);
    }, { passive: false });

    const pts = new Map();
    let last = null, pinch = 0;
    stage.addEventListener("pointerdown", e => {
      stage.setPointerCapture(e.pointerId);
      pts.set(e.pointerId, { x: e.clientX, y: e.clientY });
      last = { x: e.clientX, y: e.clientY };
      pinch = pts.size === 2 ? dist() : 0;
      stage.classList.add("grab");
    });
    const dist = () => { const [a, b] = [...pts.values()]; return Math.hypot(a.x - b.x, a.y - b.y); };
    stage.addEventListener("pointermove", e => {
      if (!pts.has(e.pointerId)) return;
      pts.set(e.pointerId, { x: e.clientX, y: e.clientY });
      if (pts.size === 2 && pinch) {
        const d = dist(), [a, b] = [...pts.values()], r = stage.getBoundingClientRect();
        zoomAt(st.k * (d / pinch), (a.x + b.x) / 2 - r.left, (a.y + b.y) / 2 - r.top);
        pinch = d;
      } else if (pts.size === 1 && last) {
        st.x += e.clientX - last.x;
        st.y += e.clientY - last.y;
        last = { x: e.clientX, y: e.clientY };
        apply();
      }
    });
    const up = e => { pts.delete(e.pointerId); pinch = 0; last = pts.size === 1 ? [...pts.values()][0] : null; if (!pts.size) stage.classList.remove("grab"); };
    stage.addEventListener("pointerup", up);
    stage.addEventListener("pointercancel", up);
    stage.addEventListener("dblclick", () => (st.k > st.fit * 1.05 ? fit(false) : zoomTo(Math.min(MAX_SCALE, Math.max(1, st.fit * 2.5)))));

    const drag = e => { const r = miniWorld.getBoundingClientRect(); centerOn((e.clientX - r.left) / mapScale, (e.clientY - r.top) / mapScale); };
    mini.addEventListener("pointerdown", e => { mini.setPointerCapture(e.pointerId); drag(e); mini.dataset.drag = "1"; });
    mini.addEventListener("pointermove", e => { if (mini.dataset.drag) drag(e); });
    mini.addEventListener("pointerup", () => delete mini.dataset.drag);

    const STEP = 80;
    root.addEventListener("keydown", e => {
      const k = e.key;
      if (k === "Escape") close();
      else if (k === "+" || k === "=") zoomBy(1.35);
      else if (k === "-" || k === "_") zoomBy(1 / 1.35);
      else if (k === "0") fit(false);
      else if (k === "1") zoomTo(1);
      else if (k === "m" || k === "M") toggleMap();
      else if (k === "ArrowLeft") { st.x += STEP; apply(); }
      else if (k === "ArrowRight") { st.x -= STEP; apply(); }
      else if (k === "ArrowUp") { st.y += STEP; apply(); }
      else if (k === "ArrowDown") { st.y -= STEP; apply(); }
      else return;
      e.preventDefault();
      e.stopPropagation();
    });
    root.addEventListener("click", e => { if (e.target === root) close(); });
    window.addEventListener("resize", apply);
    ui.cleanup = () => window.removeEventListener("resize", apply);
    fit(true);
  };

  function close() {
    if (!ui) return;
    ui.cleanup();
    ui.root.remove();
    document.documentElement.classList.remove("mz-open");
    ui.opener?.focus?.();
    ui = null;
  }

  const diagramOf = target => {
    const box = target.closest?.(".markdown-section .mermaid, .markdown-section .dg");
    const svg = box && [...box.querySelectorAll("svg")].find(s => s.getBoundingClientRect().width > 0);
    return svg ? { box, svg } : null;
  };

  document.addEventListener("click", e => {
    if (e.target.closest("a")) return;
    const d = diagramOf(e.target);
    if (d) open(d.svg, d.box);
  });
  document.addEventListener("keydown", e => {
    if ((e.key === "Enter" || e.key === " ") && !ui && e.target.classList?.contains("mermaid")) {
      const d = diagramOf(e.target);
      if (d) { e.preventDefault(); open(d.svg, d.box); }
    }
  });

  const decorate = () => {
    for (const box of document.querySelectorAll(".markdown-section .mermaid, .markdown-section .dg")) {
      if (box.dataset.mz || !box.querySelector("svg")) continue;
      box.dataset.mz = "1";
      box.tabIndex = 0;
      box.setAttribute("role", "button");
      box.setAttribute("aria-label", "Open diagram in a zoomable view");
      box.title = "Click to zoom";
    }
  };
  new MutationObserver(decorate).observe(document.documentElement, { childList: true, subtree: true });
})();
