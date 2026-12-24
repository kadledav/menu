// Dishes that are being cooked on this phone: the recipe, the step and the times
// that run. Kept in the browser, so that they survive a locked phone, a page
// loaded again and a lost connection.

const KEY = 'menu-cooking';
/** Changes with the shape of what is stored; another one is thrown away. */
const VERSION = 1;
const HOUR_MS = 3600_000;
/** After that it is another evening. */
const KEPT_MS = 18 * HOUR_MS;
/** So long after the last touch an app opened anew goes back to the stove. */
const RETURNS_MS = HOUR_MS / 2;
/** A sound that comes later than this would only confuse. */
const LATE_MS = 5000;

// Only what cannot be stored, as long as the page lasts. A copy of the rest would
// outlive a logout in another tab.
let memory = null;

function stored() {
  try {
    const kept = JSON.parse(localStorage.getItem(KEY));
    return kept?.version === VERSION ? kept.dishes : {};
  } catch {
    return {};
  }
}

const read = (now) => Object.fromEntries(
  Object.entries(memory ?? stored()).filter(([, dish]) => now - dish.touched < KEPT_MS));

function write(dishes) {
  try {
    localStorage.setItem(KEY, JSON.stringify({ version: VERSION, dishes }));
    memory = null;
  } catch {
    memory = dishes;
  }
}

/** The dish with that meal, or null when nobody cooks it now. */
export const openDish = (meal, now = Date.now()) => read(now)[meal] ?? null;

/** A dish that somebody just starts with. `address` leads back to it. */
export const newDish = (recipe, address) => ({ meal: recipe.id, recipe, address, step: 0, timers: [], away: false });

export function keepDish(dish, now = Date.now()) {
  write({ ...read(now), [dish.meal]: { ...dish, touched: now } });
}

/** It is cooked. */
export function dropDish(meal, now = Date.now()) {
  const { [meal]: _, ...others } = read(now);
  write(others);
}

export function dropDishes() {
  memory = null;
  try {
    localStorage.removeItem(KEY);
  } catch { /* nothing was stored */ }
}

/** The dish with other times running: one more, or one less. */
export const withTimer = (dish, minutes, now = Date.now()) => ({
  ...dish, timers: [...dish.timers, { step: dish.step, minutes, end: now + minutes * 60_000 }],
});
export const withoutTimer = (dish, timer) => ({ ...dish, timers: dish.timers.filter((other) => other !== timer) });

/** The times that still run. */
export const running = ({ timers }, now = Date.now()) => timers.filter(({ end }) => end > now);

/** Did a time run out since the last look, just now? One that ended while nobody could see it needs no sound. */
export const isOverNow = ({ timers }, lastLook, now = Date.now()) =>
  timers.some(({ end }) => end > lastLook && end <= now && now - end < LATE_MS);

/** The dishes with a time that ran out since the last look, also when that was a while ago. */
export const dishesOver = (lastLook, now = Date.now()) => Object.values(read(now)).filter(
  ({ timers }) => timers.some(({ end }) => end > lastLook && end <= now && now - end < RETURNS_MS));

/** Does any time run on this phone? */
export const anyRuns = (now = Date.now()) => Object.values(read(now)).some((dish) => running(dish, now).length);

/**
 * What to say of the times of a dish while something else is on the screen: `rest` of
 * the one that ends first, and whether another one `isOver` and nobody was there yet.
 */
export function timesOf(dish, now = Date.now()) {
  const ends = running(dish, now).map(({ end }) => end);
  return {
    rest: ends.length ? left(Math.min(...ends), now) : null,
    isOver: dish.timers.some(({ end }) => end <= now && now - end < RETURNS_MS),
  };
}

/** Does it have a time that runs, or ran out not long ago? */
export function isTimed(dish, now = Date.now()) {
  const { rest, isOver } = timesOf(dish, now);
  return Boolean(rest) || isOver;
}

/** Such dishes, the last touched first. */
export const timedDishes = (now = Date.now()) =>
  Object.values(read(now)).filter((dish) => isTimed(dish, now)).sort((a, b) => b.touched - a.touched);

/** The dish somebody is in the middle of, the one touched last; null when nothing is started. */
export function startedDish(now = Date.now()) {
  const dishes = Object.values(read(now)).filter((dish) => dish.step > 0 || dish.timers.length);
  return dishes.sort((a, b) => b.touched - a.touched)[0] ?? null;
}

/**
 * Where an app that was just opened belongs: to the dish touched not long ago, or
 * with a time that runs, unless somebody left it on purpose.
 */
export function stove(now = Date.now()) {
  const dishes = Object.values(read(now)).filter(({ away, touched, timers }) =>
    !away && (now - touched < RETURNS_MS || running({ timers }, now).length));
  dishes.sort((a, b) => b.touched - a.touched);
  return dishes[0]?.address ?? null;
}

/** Does this address lead to the dinner of this day of the plan, and that has another one now? */
export function isCalledOff(address, day) {
  const [, meal, date] = address.match(/^#\/varit\/(\d+)\/\w+\/([\d-]+)$/) ?? [];
  return date === day.date && Number(meal) !== day.meal?.id;
}

/** "12:05" that is left to `end`, or null when it is over. */
export function left(end, now = Date.now()) {
  const seconds = Math.ceil((end - now) / 1000);
  if (seconds <= 0) return null;
  const two = (value) => String(value).padStart(2, '0');
  const [hours, minutes] = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60];
  return `${hours ? `${hours}:${two(minutes)}` : minutes}:${two(seconds % 60)}`;
}
