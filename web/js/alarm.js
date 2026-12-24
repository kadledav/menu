// The end of a countdown is told on every screen, not only on the one of the dish.

import { allowBell, ring } from './bell.js';
import { anyRuns, dishesOver, isOverNow } from './cooking.js';
import { notice } from './dom.js';

const EVERY_MS = 500;

/** Watches the times of all the dishes as long as the page is open. */
export function keepAlarm() {
  let lastLook = Date.now();
  setInterval(() => {
    // What ends meanwhile is told when somebody comes back.
    if (document.hidden) return;
    const now = Date.now();
    const over = dishesOver(lastLook, now);
    if (over.some((dish) => isOverNow(dish, lastLook, now))) ring();
    lastLook = now;
    // The screen of the dish shows it by itself.
    const elsewhere = over.filter(({ address }) => address !== location.hash);
    if (elsewhere.length) notice(elsewhere.map(({ recipe }) => `${recipe.name}: čas vypršel.`).join(' '));
  }, EVERY_MS);
  // After the page was loaded again, any tap lets the times that run make a sound.
  document.addEventListener('click', () => { if (anyRuns()) allowBell(); });
}
