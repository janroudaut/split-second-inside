"use strict";
const CACHE = "ss-docs-offline";
self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", e => e.waitUntil(self.clients.claim()));
self.addEventListener("fetch", e => {
  const r = e.request, u = new URL(r.url);
  if (r.method !== "GET" || u.origin !== location.origin) return;
  e.respondWith((async () => {
    const cache = await caches.open(CACHE);
    try {
      const res = await fetch(r);
      if (res.ok && await cache.match(r, { ignoreSearch: true })) cache.put(r, res.clone());
      return res;
    } catch (err) {
      const hit = await cache.match(r, { ignoreSearch: true }) || (r.mode === "navigate" && await cache.match(new URL("docs/", location).href));
      if (hit) return hit;
      throw err;
    }
  })());
});
