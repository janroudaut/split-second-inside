"use strict";
/* "Offline" button of the top bar: caches the docs (pages, diagrams, assets, search) for reading without a network. */
(() => {
  const root = new URL("..", document.currentScript.src), CACHE = "ss-docs-offline";
  if (!("serviceWorker" in navigator) || !window.caches || !isSecureContext) return;
  const btn = Object.assign(document.createElement("button"), { type: "button", className: "hubnav-offline" });
  const mb = n => (n / 1048576).toFixed(1) + " MB";
  const label = (text, title) => { btn.textContent = text; btn.title = title; };
  const stateNow = async () => {
    try {
      const c = await caches.open(CACHE), n = (await c.keys()).length;
      const man = await (await fetch(new URL("offline.json", root), { cache: "no-store" })).json().catch(() => null);
      if (n && man && n >= man.files.length) label("\u2713 Offline", "The docs are available offline. Click to remove or update.");
      else label("\u21e3 Offline", "Download the docs (about " + mb(man ? man.bytes : 0) + ") to read them without a network.");
      btn.dataset.state = n ? "on" : "off";
    } catch (e) { label("\u21e3 Offline", "Download the docs to read them without a network."); }
  };
  const install = async () => {
    btn.disabled = true;
    try {
      await navigator.serviceWorker.register(new URL("sw.js", root), { scope: root.pathname });
      await navigator.serviceWorker.ready;
      const man = await (await fetch(new URL("offline.json", root), { cache: "no-store" })).json();
      const c = await caches.open(CACHE);
      const urls = man.files.map(f => new URL(f, root).href);
      let done = 0, bytes = 0, failed = 0, i = 0;
      const worker = async () => {
        while (i < urls.length) {
          const u = urls[i++];
          try {
            const r = await fetch(u, { cache: "reload" });
            if (!r.ok) throw new Error(r.status);
            bytes += +r.headers.get("content-length") || 0;
            await c.put(u, r);
          } catch (e) { failed++; }
          label(Math.round(++done / urls.length * 100) + " %", "Downloading the docs for offline reading");
        }
      };
      await Promise.all(Array.from({ length: 6 }, worker));
      if (failed) { label("\u26a0 Offline", failed + " files could not be saved; click to retry."); }
      else await stateNow();
    } catch (e) { label("\u21e3 Offline", "Offline mode failed: " + e.message); }
    btn.disabled = false;
  };
  const remove = async () => {
    await caches.delete(CACHE);
    for (const r of await navigator.serviceWorker.getRegistrations()) await r.unregister();
    await stateNow();
  };
  btn.addEventListener("click", async () => {
    if (btn.dataset.state === "on" && btn.textContent.startsWith("\u2713") && confirm("Remove the offline copy of the docs? (Cancel updates it instead.)")) return remove();
    install();
  });
  const mount = () => {
    const bar = document.querySelector(".hubnav");
    if (bar && !btn.isConnected) bar.append(btn);
  };
  new MutationObserver(mount).observe(document.documentElement, { childList: true, subtree: true });
  mount();
  stateNow();
})();
