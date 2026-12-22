// 起動は常に手元のキャッシュから行い、裏で新しい版を取りに行く。次に開いたとき新しい版になる。
// 新しい版の部品がすべて揃うまで index.html を差し替えないので、新旧が混ざらない。
const CACHE = "em-1";
const FIXED = ["content.v1.json", "manifest.webmanifest", "icon.svg", "icon-180.png", "icon-512.png"];

async function refresh() {
  const cache = await caches.open(CACHE);
  const res = await fetch("./", { cache: "no-cache" });
  if (!res.ok) return;
  const html = await res.clone().text();
  // Trunk が付けたハッシュ入りのファイル名を拾う
  const files = [...new Set([...html.matchAll(/["'](?:\.?\/)?([\w./-]+\.(?:js|wasm|css))["']/g)].map((m) => m[1].split("/").pop()))];
  await Promise.all(files.map(async (f) => (await cache.match(f)) || cache.add(f)));
  await cache.addAll(FIXED.map((f) => new Request(f, { cache: "no-cache" })));
  await cache.put("./", res);
  const keep = new Set([...files, ...FIXED].map((f) => new URL(f, registration.scope).href).concat(registration.scope));
  for (const r of await cache.keys()) if (!keep.has(r.url)) await cache.delete(r);
}

self.addEventListener("install", (e) => e.waitUntil(refresh().then(() => self.skipWaiting())));
self.addEventListener("activate", (e) => e.waitUntil(self.clients.claim()));
self.addEventListener("fetch", (e) => {
  if (e.request.method !== "GET" || !e.request.url.startsWith(registration.scope)) return;
  const nav = e.request.mode === "navigate";
  if (nav) e.waitUntil(refresh().catch(() => {}));
  e.respondWith(
    caches
      .open(CACHE)
      .then((c) => c.match(nav ? "./" : e.request, { ignoreSearch: true }))
      .then((hit) => hit || fetch(e.request)),
  );
});
