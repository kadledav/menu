// Keeps the files of the app in the phone, so that it opens without a connection.
// Nothing of the household is ever here: whatever comes from /api goes past it.
//
// The server puts VERSION and FILES in front of this.

const PREFIX = 'menu-shell-';
const CACHE = PREFIX + VERSION;

/** Only a file of this very version: not an error, a login of a proxy or an older one. */
async function load(path) {
  const response = await fetch(path, { cache: 'reload', credentials: 'same-origin' });
  const isOurs = response.ok && !response.redirected && response.headers.get('Menu-Version') === VERSION;
  if (!isOurs) throw new Error(`${path} is not of version ${VERSION}`);
  return response;
}

async function install() {
  const responses = await Promise.all(FILES.map(load));
  const cache = await caches.open(CACHE);
  await Promise.all(responses.map((response, index) => cache.put(FILES[index], response)));
  await skipWaiting();
}

async function activate() {
  const names = await caches.keys();
  await Promise.all(names.filter((name) => name.startsWith(PREFIX) && name !== CACHE).map((name) => caches.delete(name)));
  await clients.claim();
}

async function answer(request, path) {
  const cache = await caches.open(CACHE);
  return (await cache.match(path)) ?? fetch(request);
}

addEventListener('install', (event) => event.waitUntil(install()));
addEventListener('activate', (event) => event.waitUntil(activate()));
addEventListener('fetch', (event) => {
  const { origin, pathname } = new URL(event.request.url);
  if (event.request.method !== 'GET' || origin !== location.origin || !FILES.includes(pathname)) return;
  event.respondWith(answer(event.request, pathname));
});
