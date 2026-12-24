// The planning of a week that is under way. It is kept in the browser: it
// belongs to the phone two people are just looking at, it has to survive a lost
// connection, and another phone must not run into it. The server learns of it
// only by the questions and by the finished week.

import { post } from './api.js';
import { addDays } from './format.js';

const KEY = 'menu-walk';
/** Changes with the shape of what is stored; another one is thrown away. */
const VERSION = 1;

// Where nothing can be stored, the walk lasts as long as the page.
let memory = null;

function read() {
  try {
    return JSON.parse(localStorage.getItem(KEY)) ?? memory;
  } catch {
    return memory;
  }
}

/** The walk to go on with, or null. An unfinished one is dropped after the next day. */
export function openWalk(today) {
  const walk = read();
  if (!walk) return null;
  const isKnown = walk.version === VERSION && Array.isArray(walk.days);
  if (isKnown && addDays(walk.touched, 1) >= today && walk.days.some((day) => day.date >= today)) return walk;
  dropWalk();
  return null;
}

export function keepWalk(walk, today) {
  const kept = { ...walk, version: VERSION, touched: today };
  try {
    localStorage.setItem(KEY, JSON.stringify(kept));
    memory = null;
  } catch {
    memory = kept;
  }
}

export function dropWalk() {
  memory = null;
  try {
    localStorage.removeItem(KEY);
  } catch { /* nothing was stored */ }
}

const freshDay = ({ date, revision }, who) => ({
  date,
  who,
  revision,
  // open: to be decided, meal: agreed on, nobody: no cooking, left: as it is.
  state: 'open',
  offer: null,
  // What can be taken back on this day, the last one at the end.
  undo: [],
  // The day in the plan, when somebody else changed it meanwhile.
  theirs: null,
});

/** A walk through the chosen days. What `earlier` decided about them stays. */
export function newWalk({ monday, days, options, earlier }) {
  const known = new Map(earlier?.days.map((day) => [day.date, day]));
  return {
    monday,
    ...options,
    days: days.map(({ day, who }) => {
      const before = known.get(day.date);
      return before?.who === who ? before : freshDay(day, who);
    }),
    refused: earlier?.refused ?? [],
    // The day on the screen, null for the overview.
    at: 0,
    // Was the day opened from the overview? Then it leads back there.
    single: false,
  };
}

/** Opens one more day of the same week. */
export function withDay(walk, day, who) {
  const days = [...walk.days, freshDay(day, who)].sort((a, b) => (a.date < b.date ? -1 : 1));
  return { ...walk, days, at: days.findIndex(({ date }) => date === day.date), single: true };
}

/** The walk with a change of the day on the screen. */
export const withChange = (walk, change) => ({
  ...walk, days: walk.days.map((day, index) => (index === walk.at ? { ...day, ...change } : day)),
});

/** What the server needs to know to offer a meal for `date`. */
export const question = (walk, date) => ({
  date,
  days: walk.days
    .filter((day) => day.state !== 'left' || day.date === date)
    .map((day) => ({
      date: day.date,
      who: day.state === 'nobody' && day.date !== date ? 'nobody' : day.who,
      meal_id: day.state === 'meal' && day.date !== date ? day.offer.meal.id : null,
    })),
  refused: walk.refused,
  workday_minutes: walk.workday_minutes,
  prefer_at_home: walk.prefer_at_home,
  new_dishes: walk.new_dishes,
});

/** What was decided, to be written into the plan. */
export const agreed = (walk) => walk.days
  .filter((day) => day.state === 'meal' || day.state === 'nobody')
  .map((day) => ({
    date: day.date,
    who: day.state === 'nobody' ? 'nobody' : day.who,
    meal_id: day.state === 'meal' ? day.offer.meal.id : null,
    revision: day.revision,
  }));

/** Can the offer kept with a day still be shown, or is another one needed? */
export function isOfferValid(walk, day) {
  if (!day.offer) return false;
  if (day.state === 'meal') return true;
  const { id } = day.offer.meal;
  return !walk.refused.includes(id)
    && !walk.days.some((other) => other.state === 'meal' && other.offer.meal.id === id);
}

/** Does the plan say what was decided? */
function isSame(day, now) {
  if (day.state === 'nobody') return now.who === 'nobody';
  return now.who === day.who && now.meal?.id === day.offer.meal.id;
}

/**
 * Compares a walk with the plan as it is now. Answers the walk brought up to
 * date, names of agreed meals that were removed meanwhile, how many days are
 * over, and whether everything agreed on is in the plan already.
 */
export async function review(walk) {
  const current = await post('/planning/review', {
    days: walk.days.map((day) => ({ date: day.date, meal_id: day.offer?.meal.id ?? null })),
  });
  const lost = [];
  let isSaved = true;
  const days = walk.days.flatMap((day, index) => {
    const { now, past, meal } = current[index];
    if (past) return [];
    const next = { ...day, theirs: null, offer: meal && { ...day.offer, meal } };
    if (day.state === 'meal' && !meal) {
      lost.push(day.offer.meal.name);
      next.state = 'open';
    }
    const decided = next.state === 'meal' || next.state === 'nobody';
    const changed = now.revision !== day.revision;
    if (decided && !(changed && isSame(next, now))) isSaved = false;
    if (changed && decided && !isSame(next, now)) next.theirs = now;
    else next.revision = now.revision;
    return [next];
  });
  const over = walk.days.length - days.length;
  const at = walk.at === null ? null : Math.max(0, walk.at - over);
  return { walk: { ...walk, days, at }, lost, over, isSaved: isSaved && !over && !lost.length };
}

/** What a review found, for a notice. */
export const whatChanged = ({ over, lost }) => [
  over > 0 && 'Mezitím začal nový den, ten minulý z plánování vypadl.',
  lost.length > 0 && `${lost.join(', ')}: tohle jídlo už v seznamu není, vyber jiné.`,
].filter(Boolean).join(' ');
