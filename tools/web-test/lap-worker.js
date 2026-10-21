// Worker of lap.html (docs/45): owns the archives, the simulation and the GPU; the page posts pad snapshots.
import init, { lap_start, lap_input, lap_resize, lap_stats, lap_menu_start, lap_menu_key, lap_pp_names, lap_pp_preload, lap_pp_fire, lap_pause } from "./pkg/ss_web.js";

const ready = init();
self.onmessage = async ({ data: m }) => {
  try {
    await ready;
    if (m.type === "start") {
      const stats = await lap_start(m.canvas, m.files, m.level, m.bc, m.rate, m.backend, m.tune);
      self.postMessage({ type: "started", stats });
    } else if (m.type === "menu_start") {
      const summary = await lap_menu_start(m.canvas, m.files, m.bc, m.rate, m.backend, m.lang, m.settings, m.profile, m.tune);
      self.postMessage({ type: "menu", summary });
    } else if (m.type === "pause") lap_pause(m.on);
    else if (m.type === "pp_names") {
      try { self.postMessage({ type: "pp_names", names: JSON.parse(await lap_pp_names(m.files, m.level)) }); } catch (e) { self.postMessage({ type: "pp_names", error: String(e && e.message || e) }); }
    } else if (m.type === "pp_preload") {
      try { self.postMessage({ type: "pp_loaded", name: m.name, text: await lap_pp_preload(m.name) }); } catch (e) { self.postMessage({ type: "pp_loaded", name: m.name, error: String(e && e.message || e) }); }
    } else if (m.type === "pp_fire") {
      try { self.postMessage({ type: "pp_fired", name: m.name, text: await lap_pp_fire(m.name) }); } catch (e) { self.postMessage({ type: "pp_fired", name: m.name, error: String(e && e.message || e) }); }
    } else if (m.type === "key") lap_menu_key(m.code, m.down);
    else if (m.type === "input") lap_input(m.pads);
    else if (m.type === "resize") lap_resize(m.w, m.h);
    else if (m.type === "stats") self.postMessage({ type: "stats", json: lap_stats(), heap: performance.memory ? performance.memory.usedJSHeapSize : 0 });
  } catch (e) {
    self.postMessage({ type: "error", text: String(e && e.message || e) });
  }
};
