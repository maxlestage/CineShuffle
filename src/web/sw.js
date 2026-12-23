// Le service worker de CineShuffle : le site s'ouvre et tire au sort même sans réseau.
// (`src/web/pwa.rs` remplit les noms en majuscules entourés de deux traits bas.)
//
// Plusieurs sites partagent l'origine de GitHub Pages, donc aussi les caches : tout cache
// de CineShuffle commence par PREFIX, et seuls ceux-là sont effacés.
const PREFIX = "cineshuffle-";
const CACHE = PREFIX + "__VERSION__"; // l'empreinte du site : nouvelle à chaque publication
const BASE = __BASE__;
const PRECACHE = __PRECACHE__;
const NETWORK_ONLY = __NETWORK_ONLY__;
const OFFLINE = __OFFLINE__;

self.addEventListener("install", (event) => {
  // « reload » : une ancienne copie du navigateur ne doit pas entrer dans le nouveau cache.
  event.waitUntil(
    caches.open(CACHE)
      .then((cache) => cache.addAll(PRECACHE.map((url) => new Request(url, { cache: "reload" }))))
      .then(() => self.skipWaiting()),
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches.keys()
      .then((names) => Promise.all(
        names.filter((name) => name.startsWith(PREFIX) && name !== CACHE).map((name) => caches.delete(name)),
      ))
      .then(() => self.clients.claim()),
  );
});

async function save(request, response) {
  if (response.ok && response.type === "basic") {
    await (await caches.open(CACHE)).put(request, response);
  }
}

// Une page : le réseau d'abord, toujours à jour. Sans réseau, sa copie, sinon la page
// « Pas de réseau ».
async function page(event) {
  const { request } = event;
  try {
    const response = await fetch(request);
    event.waitUntil(save(request, response.clone()));
    return response;
  } catch {
    const cache = await caches.open(CACHE);
    return (await cache.match(request, { ignoreSearch: true }))
      || (await cache.match(OFFLINE))
      || Response.error();
  }
}

// Un fichier : la copie tout de suite, rafraîchie derrière.
async function file(event) {
  const { request } = event;
  const cached = await (await caches.open(CACHE)).match(request);
  const network = fetch(request).then((response) => {
    event.waitUntil(save(request, response.clone()));
    return response;
  });
  if (!cached) return network;
  event.waitUntil(network.catch(() => {}));
  return cached;
}

self.addEventListener("fetch", (event) => {
  const { request } = event;
  const url = new URL(request.url);
  if (request.method !== "GET" || url.origin !== self.location.origin) return;
  if (!url.pathname.startsWith(BASE)) return;
  if (NETWORK_ONLY.some((prefix) => url.pathname.startsWith(prefix))) return;
  event.respondWith(request.mode === "navigate" ? page(event) : file(event));
});
