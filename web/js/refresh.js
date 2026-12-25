// Screens that several phones use at once keep themselves up to date.

import { LoginNeeded } from './api.js';

const EVERY_MS = 15_000;

const top = (row) => row.getBoundingClientRect().top;

/**
 * Draws so that the rows in view stay where they are, also when some above them
 * come or go. Safari does not do that by itself.
 */
export function inPlace(element, draw) {
  const rows = scrollY > 0 ? [...element.querySelectorAll('li')].filter((row) => top(row) > 0) : [];
  const before = rows.map((row) => [row, top(row)]);
  draw();
  const [row, y] = before.find(([kept]) => kept.isConnected) ?? [];
  if (row) scrollBy({ top: top(row) - y, behavior: 'instant' });
}

const isStill = matchMedia('(prefers-reduced-motion: reduce)');
const SLIDE_MS = 180;

/** The same, and rows that have to move slide there. Returns those. */
export function sliding(element, draw) {
  const isInView = (y) => y > -100 && y < innerHeight;
  const before = new Map([...element.querySelectorAll('li')].map((row) => [row, top(row)]));
  inPlace(element, draw);
  const moved = new Set();
  const after = [...before].filter(([row]) => row.isConnected).map(([row, y]) => [row, y, top(row)]);
  for (const [row, from, to] of after) {
    if (Math.abs(from - to) < 1 || !(isInView(from) || isInView(to))) continue;
    moved.add(row);
    if (isStill.matches) continue;
    row.animate([{ transform: `translateY(${from - to}px)` }, {}], { duration: SLIDE_MS, easing: 'ease-out' });
  }
  return moved;
}

/** Calls `look` every 15 seconds that somebody may look at `element`, as long as it is on the page. */
export function lookOften(element, look) {
  const timer = setInterval(async () => {
    if (!element.isConnected) clearInterval(timer);
    else if (!document.hidden) await look();
  }, EVERY_MS);
}

/** When to try again after the return to the app: a phone that just woke up may not be online yet. */
const RETRY_MS = [2000, 5000];

/**
 * Calls `look` whenever somebody comes back to the app, and again in a while when it
 * answers false. Returns a function that does the same at once.
 */
export function onReturn(look) {
  let last = 0;
  const go = async () => {
    const turn = ++last;
    const isWanted = () => turn === last && !document.hidden;
    if (!isWanted() || await look() !== false) return;
    for (const wait of RETRY_MS) {
      await new Promise((resolve) => { setTimeout(resolve, wait); });
      if (!isWanted() || await look() !== false) return;
    }
  };
  document.addEventListener('visibilitychange', go);
  return go;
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
