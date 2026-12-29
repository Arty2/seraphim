// Keeps the page itself on the device, so it opens, says what it waits for and has Debug
// while the PC can't be reached. Only the files anyone may have, before joining too: nothing
// of the show, no picture and no answer to a joined device is kept.
// Browsers run it only where they trust the certificate (app.js, keepPage, says if not).

/** serve.rs, FILES, without this one, and the words; a test there compares them. */
const FILES = [
  "/", "/app.css", "/app.js", "/face.js", "/video.js", "/live.js", "/thumbs.js", "/share.js", "/debug.js",
  "/qr.js", "/draw.js", "/icons.svg", "/seraphim.svg", "/manifest.webmanifest", "/words.json",
];
const KEPT = "page";
/** Past it the PC counts as gone: a browser itself would wait for minutes. */
const WAIT_MS = 3000;

/** The kept page is one whole Seraphim's: all of it is replaced, or none. */
const keep = async () => (await caches.open(KEPT)).addAll(FILES);

/** The last page opened came from here: then its files do too, at once, and of the same version. */
let away = false;

async function answer(request, path) {
  const opens = request.mode === "navigate";
  if (opens || !away) {
    let late = 0;
    try {
      const got = await Promise.race([
        fetch(request),
        new Promise((_, no) => { late = setTimeout(() => no(new Error("no answer")), WAIT_MS); }),
      ]);
      if (opens) away = false;
      return got;
    } catch {
      if (opens) away = true;
    } finally {
      clearTimeout(late);
    }
  }
  return (await (await caches.open(KEPT)).match(path)) ?? fetch(request);
}

addEventListener("install", (e) => e.waitUntil(keep().then(() => skipWaiting())));
addEventListener("activate", (e) => e.waitUntil(clients.claim()));
addEventListener("fetch", (e) => {
  const url = new URL(e.request.url);
  if (e.request.method !== "GET" || url.origin !== location.origin || !FILES.includes(url.pathname)) return;
  const answered = answer(e.request, url.pathname);
  e.respondWith(answered);
  // The PC may have another Seraphim by now.
  if (e.request.mode === "navigate") e.waitUntil(answered.then(() => !away && keep()).catch(() => {}));
});
