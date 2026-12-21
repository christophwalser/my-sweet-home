// Service worker of the web app. It keeps one page on the device, the one that says that the
// server cannot be reached; everything else always comes from the server.

// Another name when offline.html changes: the browsers fetch it again then
const KEPT = "offline-1";
const OFFLINE = "/offline.html";

self.addEventListener("install", (event) => {
  self.skipWaiting();
  const page = new Request(OFFLINE, { cache: "reload" });
  event.waitUntil(caches.open(KEPT).then((kept) => kept.add(page)));
});

self.addEventListener("activate", (event) => {
  const old = (names) => names.filter((name) => name !== KEPT);
  event.waitUntil(
    caches
      .keys()
      .then((names) => Promise.all(old(names).map((name) => caches.delete(name))))
      .then(() => self.clients.claim()),
  );
});

async function page(request) {
  try {
    const response = await fetch(request);
    // 502 to 504: the proxy is there, the server behind it is not
    if (response.status < 502 || response.status > 504) return response;
  } catch {
    // No connection at all
  }
  return (await caches.match(OFFLINE)) ?? Response.error();
}

self.addEventListener("fetch", (event) => {
  const { mode, url } = event.request;
  // A download is a navigation too: the offline page would be saved as a home
  const isPage = mode === "navigate" && !new URL(url).pathname.startsWith("/api/");
  if (isPage) event.respondWith(page(event.request));
});
