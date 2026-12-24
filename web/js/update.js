// The page is kept in the phone, so it opens without a connection. This sees to
// it that it is the same version as the server has.

import { isBusy, watchVersion } from './api.js';
import { hasUnsavedInput } from './dom.js';

const WORKER = '/sw.js';
/** The version the page was loaded again for, so that it is done only once. */
const RELOADED = 'menu-reloaded';
const TRY_AGAIN_MS = 2000;

const here = document.querySelector('meta[name="version"]')?.content;
const workers = navigator.serviceWorker;
/** The version that is being loaded. */
let wanted;

/** Loads the page again as soon as nobody loses anything by it. */
function reload(version) {
  if (hasUnsavedInput() || isBusy()) {
    setTimeout(() => reload(version), TRY_AGAIN_MS);
    return;
  }
  try {
    if (sessionStorage.getItem(RELOADED) === version) return;
    sessionStorage.setItem(RELOADED, version);
  } catch {
    // It could go round and round.
    return;
  }
  location.reload();
}

/** The new files into the phone first, then the page from them. */
async function renew(version) {
  if (version === null && !await isOlder()) throw new Error('Something else answered.');
  const registration = await workers?.getRegistration().catch(() => null);
  if (registration) {
    // A server from before there was a worker cannot give another one.
    if (version === null) await retire(registration);
    else await registration.update();
  }
  const worker = registration?.installing ?? registration?.waiting;
  if (worker && version !== null) {
    await new Promise((resolve) => {
      worker.addEventListener('statechange', () => {
        if (['activated', 'redundant'].includes(worker.state)) resolve();
      });
    });
    if (worker.state === 'redundant') throw new Error('The new files could not be loaded.');
  }
  reload(version ?? 'older');
}

/** Is it really this app, of a version before 0.4? The worker leaves this page alone. */
async function isOlder() {
  const response = await fetch('/index.html', { cache: 'no-store' });
  return response.ok && !response.headers.has('Menu-Version')
    && (await response.text()).includes('src="/js/main.js"');
}

async function retire(registration) {
  await registration.unregister();
  await Promise.all((await caches.keys()).map((name) => caches.delete(name)));
}

export function keepUpdated() {
  watchVersion((version) => {
    if (version === here || version === wanted) return;
    wanted = version;
    // The next answer of the server tries it again.
    renew(version).catch(() => { wanted = undefined; });
  });
  // Only pages from https, or from the same computer, may have a worker.
  workers?.register(WORKER, { updateViaCache: 'none' }).catch(() => {});
}
