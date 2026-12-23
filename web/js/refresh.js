// Screens that several phones use at once keep themselves up to date.

import { LoginNeeded } from './api.js';

const EVERY_MS = 15_000;

/**
 * Draws so that the rows in view stay where they are, also when some above them
 * come or go. Safari does not do that by itself.
 */
function inPlace(element, draw) {
  const top = (row) => row.getBoundingClientRect().top;
  const rows = scrollY > 0 ? [...element.querySelectorAll('li')].filter((row) => top(row) > 0) : [];
  const before = rows.map((row) => [row, top(row)]);
  draw();
  const [row, y] = before.find(([kept]) => kept.isConnected) ?? [];
  if (row) scrollBy({ top: top(row) - y, behavior: 'instant' });
}

/**
 * Loads and draws again every 15 seconds and on the return to the app, as long
 * as `element` is on the screen. Returns a function that runs a change made
 * here: what was loaded before the change ended is not drawn over it.
 */
export function keepFresh(element, load, draw) {
  let changes = 0;
  let running = 0;
  let asked = 0;
  let drawn = 0;
  let loggedOut = false;

  const refresh = async () => {
    if (!element.isConnected) {
      stop();
      return;
    }
    if (document.hidden || running) return;
    const turn = ++asked;
    const before = changes;
    let fresh;
    try {
      fresh = await load();
    } catch (error) {
      // Without a connection the last known state stays; the next try is near.
      // So it is without a login, which is asked for only once: the screen
      // stays and goes on when somebody logs in over it.
      if (!(error instanceof LoginNeeded) || loggedOut) return;
      loggedOut = true;
      throw error;
    }
    loggedOut = false;
    if (before !== changes || turn < drawn || !element.isConnected) return;
    drawn = turn;
    inPlace(element, () => draw(fresh));
  };

  const timer = setInterval(refresh, EVERY_MS);
  document.addEventListener('visibilitychange', refresh);
  addEventListener('online', refresh);
  const stop = () => {
    clearInterval(timer);
    document.removeEventListener('visibilitychange', refresh);
    removeEventListener('online', refresh);
  };

  return async (work) => {
    changes += 1;
    running += 1;
    try {
      return await work();
    } finally {
      running -= 1;
    }
  };
}
