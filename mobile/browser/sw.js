// scripts/remote.py replaces the two build constants with the exact asset list.
const prefix = "vibe-remote-";
const current = prefix + "__VERSION__";
const assets = new Set(__ASSETS__.map((name) => new URL(name, self.registration.scope).href));
self.addEventListener("install", (event) => {
  event.waitUntil(caches.open(current).then((cache) => cache.addAll([...assets])));
});
self.addEventListener("activate", (event) => {
  event.waitUntil((async () => {
    for (const name of await caches.keys()) {
      if (name.startsWith(prefix) && name !== current) await caches.delete(name);
    }
    await self.clients.claim();
  })());
});
self.addEventListener("fetch", (event) => {
  const request = event.request;
  if (request.method !== "GET" || request.headers.has("range")) return;
  const url = new URL(request.url);
  if (url.origin !== self.location.origin) return;
  if (url.pathname === "/remote/") url.pathname += "index.html";
  url.search = "";
  if (!assets.has(url.href)) return;
  event.respondWith(caches.open(current).then(async (cache) =>
    (await cache.match(url.href)) ?? fetch(request)));
});
