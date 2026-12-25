// The planning of a week that is under way. It is kept in the browser: it
// belongs to the phone two people are just looking at, it has to survive a lost
// connection, and another phone must not run into it. The server learns of it
// only by the questions and by the finished week.

import { post } from './api.js';
import { addDays, daysAsObject, isWorkday } from './format.js';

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

/** Is there anything in the plan for that day? */
const isPlanned = ({ who, meal }) => Boolean(meal) || who === 'nobody';

/**
 * Whether the evening is to be without meat, as it is `now`. An offer that nobody agreed
 * with was for the evening as it was.
 */
const withMeatless = (day, now) => {
  const isSame = Boolean(day.is_meatless) === Boolean(now.is_meatless);
  return isSame ? day : { ...day, is_meatless: Boolean(now.is_meatless), offer: day.state === 'open' ? null : day.offer };
};

const freshDay = (now, who) => ({
  date: now.date,
  who,
  revision: now.revision,
  // Leaving the day as it is means then something else than leaving it empty.
  planned: isPlanned(now),
  // open: to be decided, meal: agreed on, nobody: no cooking, left: as it is.
  state: 'open',
  offer: null,
  // Is dinner to be without meat that evening? As the server last said.
  is_meatless: Boolean(now.is_meatless),
  // What can be taken back on this day, the last one at the end.
  undo: [],
  // The day in the plan, when somebody else changed it meanwhile and nobody
  // said yet whose is it going to be.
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
      return before?.who === who ? withMeatless(before, day) : freshDay(day, who);
    }),
    refused: earlier?.refused ?? [],
    // Long meals refused for a working day: on a weekend they are welcome.
    refused_on_workdays: earlier?.refused_on_workdays ?? [],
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

export const isDecided = (day) => day.state === 'meal' || day.state === 'nobody';

/** Does the plan say what was decided? */
function isSame(day, now) {
  if (day.state === 'nobody') return now.who === 'nobody';
  return now.who === day.who && now.meal?.id === day.offer.meal.id;
}

/**
 * Will the dinner `now` in the plan go away with the walk? It is the other evening of a
 * dish whose own evening gets something else.
 */
export const losesDinner = (walk, now) => Boolean(now.meal && now.cooked_on) && walk.days.some((day) =>
  day.date === now.cooked_on && isDecided(day) && (day.state === 'nobody' || day.offer.meal.id !== now.meal.id));

/** Did somebody else decide about this day in another way? */
export const isClash = (day) => Boolean(day.theirs) && isDecided(day) && !isSame(day, day.theirs);

/** The day `at` as the other one left it, seen and accepted. */
const accepted = (day, change) => ({
  ...day, theirs: null, revision: day.theirs.revision, planned: isPlanned(day.theirs), ...change,
});

/** Settles a clash: what we agreed on replaces theirs. */
export const withOurs = (walk, date) => ({
  ...walk, days: walk.days.map((day) => (day.date === date ? accepted(day, {}) : day)),
});

/**
 * Settles a clash: theirs stays. A day of ours with the same meal is to be
 * decided again; it is opened, and `again` says which one it is.
 */
export function withTheirs(walk, date) {
  const meal = walk.days.find((day) => day.date === date).theirs.meal?.id;
  let again = null;
  const days = walk.days.map((day) => {
    if (day.date === date) return accepted(day, { state: 'left' });
    if (day.state !== 'meal' || !meal || day.offer.meal.id !== meal) return day;
    again = day;
    return { ...day, state: 'open', offer: null };
  });
  const at = again ? days.findIndex((day) => day.date === again.date) : walk.at;
  return { walk: { ...walk, days, at, single: again ? true : walk.single }, again };
}

/** Opens a day from the overview. Whoever does so sees what is planned there. */
export const withOpened = (walk, at) => ({
  ...walk,
  days: walk.days.map((day, index) => (index === at && day.theirs && !isDecided(day) ? accepted(day, {}) : day)),
  at,
  single: true,
});

// A walk stored by an older version of the page has no list of them.
const onWorkdays = (walk) => walk.refused_on_workdays ?? [];

/** The meals not to be offered for that day. */
const refusedFor = (walk, date) => (isWorkday(date) ? [...walk.refused, ...onWorkdays(walk)] : walk.refused);

/** Nobody feels like this meal, or only on working days, when it takes too long. */
export const withRefused = (walk, id, isOnWorkdays) => (isOnWorkdays
  ? { ...walk, refused_on_workdays: [...onWorkdays(walk), id] }
  : { ...walk, refused: [...walk.refused, id] });

/** That is taken back, for one meal or for all of them. */
export const withoutRefused = (walk, meal = null) => {
  const others = (ids) => ids.filter((id) => meal !== null && id !== meal);
  return { ...walk, refused: others(walk.refused), refused_on_workdays: others(onWorkdays(walk)) };
};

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
  refused: refusedFor(walk, date),
  workday_minutes: walk.workday_minutes,
  prefer_at_home: walk.prefer_at_home,
  new_dishes: walk.new_dishes,
});

/** What was decided, to be written into the plan. */
export const agreed = (walk) => walk.days
  .filter(isDecided)
  .map((day) => ({
    date: day.date,
    who: day.state === 'nobody' ? 'nobody' : day.who,
    meal_id: day.state === 'meal' ? day.offer.meal.id : null,
    // Where they agree with us, there is nothing to settle.
    revision: (day.theirs ?? day).revision,
  }));

/**
 * How the walk can end: 'unsettled' while a clash waits for a decision, 'save'
 * with something of ours to write into the plan, 'nothing' when every day stays
 * as it is there.
 */
export function ending(walk) {
  if (walk.days.some(isClash)) return 'unsettled';
  return agreed(walk).length ? 'save' : 'nothing';
}

/** Can the offer kept with a day still be shown, or is another one needed? */
export function isOfferValid(walk, day) {
  if (!day.offer) return false;
  if (day.state === 'meal') return true;
  const { id } = day.offer.meal;
  return !refusedFor(walk, day.date).includes(id)
    && !walk.days.some((other) => other.state === 'meal' && other.offer.meal.id === id);
}

/**
 * Compares a walk with the plan as it is now. Answers the walk brought up to
 * date, names of agreed meals that were removed meanwhile, how many days are
 * over, which ones somebody else planned since the last look, and whether
 * everything agreed on is in the plan already.
 */
export async function review(walk) {
  const current = await post('/planning/review', {
    days: walk.days.map((day) => ({ date: day.date, meal_id: day.offer?.meal.id ?? null })),
  });
  const lost = [];
  let isSaved = true;
  const taken = [];
  const days = walk.days.flatMap((day, index) => {
    const { now, past, meal } = current[index];
    if (past) return [];
    const next = withMeatless({ ...day, theirs: null, offer: meal && { ...day.offer, meal } }, now);
    if (day.state === 'meal' && !meal) {
      lost.push(day.offer.meal.name);
      next.state = 'open';
    }
    const decided = isDecided(next);
    const changed = now.revision !== day.revision;
    if (decided && !(changed && isSame(next, now))) isSaved = false;
    // Also a day not decided yet: a plan made meanwhile is not overwritten
    // without a word. One left as it is stays whatever it is.
    const isTaken = decided ? !isSame(next, now) : next.state === 'open' && isPlanned(now);
    if (changed && isTaken) {
      next.theirs = now;
      if (day.theirs?.revision !== now.revision) taken.push(day.date);
    } else {
      next.revision = now.revision;
      next.planned = isPlanned(now);
    }
    return [next];
  });
  const over = walk.days.length - days.length;
  const at = walk.at === null ? null : Math.max(0, walk.at - over);
  return { walk: { ...walk, days, at }, lost, over, taken, isSaved: isSaved && !over && !lost.length };
}

/** What a review found, for a notice. */
export const whatChanged = ({ walk, over, lost, taken }) => [
  over > 0 && 'Mezitím začal nový den, ten minulý z plánování vypadl.',
  lost.length > 0 && `${lost.join(', ')}: tohle jídlo už v\u00a0seznamu není, vyberte jiné.`,
  taken.length > 0 && `Na druhém telefonu mezitím někdo naplánoval ${daysAsObject(taken)}. ${
    walk.at === null ? 'Vyberte, co platí.' : 'Co platí, vyberete na konci.'}`,
].filter(Boolean).join(' ');
