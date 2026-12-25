// A planned dinner goes to another day, on a sheet: nobody cooks and it waits for
// the next free day, or two days change places. And a meal from the recipes, or one
// wanted tonight in place of the planned one, gets a day. Whatever changes the plan here
// answers what happened and how to take it back, or null when nothing did.

import { get, post } from '../api.js';
import { h, redraw, sheet } from '../dom.js';
import { addDays, alsoOn, capital, dayMonth, forWhom, mondayOf, onDay, portions, shortDay, tied, weekday } from '../format.js';

/** Plans change by a few days, not by more. */
const DAYS_AHEAD = 7;

/** The days from today on, at least to the end of the week with `date`. */
async function daysAround(date, today) {
  const sunday = addDays(mondayOf(date), 6);
  const ahead = addDays(today, DAYS_AHEAD);
  const last = ahead > sunday ? ahead : sunday;
  const mondays = [];
  for (let monday = mondayOf(today); monday <= last; monday = addDays(monday, 7)) mondays.push(monday);
  const weeks = await Promise.all(mondays.map((monday) => get(`/week/${monday}`)));
  return weeks.flat().filter((day) => day.date >= today && day.date <= last);
}

const shown = ({ date, revision }) => ({ date, revision });

/** Whoever puts a dinner there should know. It is about the evening and not its dinner. */
const meatlessNote = (day) => (day.is_meatless ? ' (večer bez\u00a0masa)' : '');

const dayRow = (day, onclick, says) => h('li', {}, h('button', { type: 'button', onclick },
  h('span', { class: 'day', 'aria-label': weekday(day.date) }, shortDay(day.date), h('small', {}, ` ${dayMonth(day.date)}`)),
  day.meal ? h('span', {}, says, tied(day.meal.name), meatlessNote(day))
    : h('span', { class: 'free' }, day.who === 'nobody' ? 'nevaříme' : `volno${meatlessNote(day)}`)));

const isFree = (day) => !day.meal && day.who !== 'nobody';

/** Food that is cooked already is good only for some days. */
const isGoodFor = (day, date) => !day.cooked_on || (date > day.cooked_on && date <= day.good_until);

/** The free day that the dinner of `day` goes to: the next one, or else an earlier one. */
function freeFor(day, days) {
  const free = days.filter((other) => isFree(other) && other.date !== day.date && isGoodFor(day, other.date));
  return free.find(({ date }) => date > day.date) ?? free[0];
}

/** " pro rodinu, 6 porcí": who a dinner that went elsewhere is for, when the server tells it. */
const by = (people) => (people ? ` ${forWhom(people.who)}${people.portions ? `, ${portions(people.portions)}` : ''}` : '');

/** `says`, and where the other evening of a dish cooked for two went by itself. */
export const withOthers = (says, moved) => moved.filter(({ again }) => again).reduce((text, { name, to, people }) => {
  const whom = by(people);
  // The same people once more are said in a word.
  const where = `druhý večer ${to ? onDay(to) : 'už v\u00a0plánu není'}${whom && text.endsWith(whom) ? ' taky' : whom}`;
  const isSame = says.startsWith(`${tied(name)}:`);
  return isSame ? `${text}, ${where}` : `${text.replace(/\.$/, '')}. ${tied(name)}: ${where}`;
}, says);

/** Is the plan of these days as it was left, by their revisions? */
async function areStill(days) {
  const mondays = [...new Set(days.map(({ date }) => mondayOf(date)))];
  const now = (await Promise.all(mondays.map((monday) => get(`/week/${monday}`)))).flat();
  return days.every(({ date, revision }) => now.some((day) => day.date === date && day.revision === revision));
}

/**
 * What `answer` to a change of the plan means: `says`, with what the server had to do
 * besides, and `undo`, which puts all of it back or nothing. That goes, and what it says
 * `isTrue`, until somebody changes one of those days again.
 */
export const changed = (says, { undo, moved }) => ({
  says: capital(withOthers(says, moved)),
  undo: () => post('/undo', { days: undo }),
  isTrue: () => areStill(undo),
});

/** Changes made by one tap: one way back for all of them, the last one first. Null when there are none. */
export const inOne = (steps) => (steps.length < 2 ? steps[0] ?? null : {
  says: steps[0].says,
  undo: async () => {
    for (const { undo } of steps.toReversed()) await undo();
  },
  isTrue: async () => (await Promise.all(steps.map(({ isTrue }) => isTrue()))).every(Boolean),
  isWaiting: steps.some(({ isWaiting }) => isWaiting),
});

/**
 * What to do with the dinner of `day` when another one takes its place: it goes away
 * only when somebody says where. `place` gets the free day it goes to, or nothing.
 */
function otherwise(day, days, place) {
  const free = freeFor(day, days);
  return [
    h('p', {}, `${capital(onDay(day.date))} je v\u00a0plánu `, h('b', {}, tied(day.meal.name)),
      day.again && `, ${alsoOn(day.again)}`, '. Co s\u00a0tím?'),
    free && h('button', { type: 'button', class: 'primary', onclick: () => place(free) }, `Přesunout ${onDay(free.date)}${meatlessNote(free)}`),
    h('button', { type: 'button', onclick: () => place() }, 'Vyřadit z\u00a0plánu'),
  ];
}

/** Plans a meal for a day; one that is planned already moves instead. */
export async function openPlacing(meal, today) {
  const days = await daysAround(today, today);
  const planned = days.find((day) => day.meal?.id === meal.id && !day.cooked_on);
  if (planned) return openMove(planned, today);
  const name = tied(meal.name);
  let done = null;
  await sheet('Naplánovat', (close) => {
    const body = h('div', { class: 'move-sheet' });
    const place = async (day, otherTo) => {
      const answer = await post('/place', { meal_id: meal.id, on: shown(day), other_to: otherTo ? shown(otherTo) : null });
      done = changed(`${name}: ${onDay(day.date)}`, answer);
      close();
    };
    const pick = (day) => (day.meal ? redraw(body, otherwise(day, days, (free) => place(day, free))) : place(day));
    body.append(
      h('p', {}, h('b', {}, name), meal.for_weekend && `, trvá ${meal.minutes} minut, hodí se spíš na víkend`),
      h('ul', { class: 'moves' }, days.map((day) => dayRow(day, () => pick(day), 'je tu: '))));
    return body;
  });
  return done;
}

/**
 * What became of a planned meal: the day it went to, or none. `people` are those the server
 * tells of, when they are others there, or guests.
 */
export function whereTo(meal, date, people) {
  return `${tied(meal.name)}: ${date ? `přesunuto ${onDay(date)}${by(people)}` : 'vyřazeno z\u00a0plánu'}`;
}

/**
 * Plans `meal` for today in place of the dinner of `day`, which goes where they say.
 * `isOfThree` when it is one of those that both phones offer.
 */
export async function openReplacing(day, meal, who, isOfThree) {
  const days = await daysAround(day.date, day.date);
  let done = null;
  await sheet('Změna plánu', (close) => h('div', { class: 'move-sheet' }, otherwise(day, days, async (free) => {
    const answer = await post('/place', { meal_id: meal.id, on: shown(day), other_to: free ? shown(free) : null, who, of_three: isOfThree });
    done = sentAway(day, free?.date, answer);
    close();
  })));
  return done;
}

/** What `answer` says of the dinner of `day` itself, when that is elsewhere now. */
const moveOf = (day, { moved }) => moved.find((dinner) => dinner.meal_id === day.meal.id && dinner.again === Boolean(day.cooked_on));

/** The dinner of `day` had to make way for another one and was meant to go to the day `to`. */
function sentAway(day, to, answer) {
  // Food that is cooked already does not wait for any day: the server knows where it went.
  const itself = day.cooked_on && answer.moved.find((dinner) => dinner.again && dinner.meal_id === day.meal.id);
  const people = answer.moved.find((dinner) => !dinner.again && dinner.meal_id === day.meal.id)?.people;
  if (!itself) return changed(whereTo(day.meal, to, people), answer);
  return changed(whereTo(day.meal, itself.to), { ...answer, moved: answer.moved.filter((dinner) => dinner !== itself) });
}

/**
 * Tonight, the day `tonight`, gets the dinner of `other`, and that day the one of tonight,
 * if there is any.
 */
export async function swapTonight(tonight, other) {
  const answer = await post('/move', { from: shown(other), to: shown(tonight), nobody_cooks: false });
  if (!tonight.meal) return changed(`${onDay(other.date)} teď není nic naplánované.`, answer);
  return sentAway(tonight, other.date, answer);
}

/**
 * What `answer` says once another dinner is planned for tonight and the one of `day`, if
 * there was any, made way by itself.
 */
export function madeWay(day, answer) {
  const gone = day.meal && moveOf(day, answer);
  return gone ? sentAway(day, gone.to, answer) : changed('Večeře je vybraná.', answer);
}

/** Cooks the dinner of `day` for the next evening, too. */
export async function cookTwice(day, today) {
  const next = addDays(day.date, 1);
  const days = await daysAround(next, today);
  const other = days.find(({ date }) => date === next);
  const name = tied(day.meal.name);
  const cook = async (free) => changed(`${name}: ${alsoOn(next)}`,
    await post('/twice', { cooked: shown(day), again: shown(other), other_to: free ? shown(free) : null }));
  if (!other.meal) return cook();
  let done = null;
  await sheet('Uvařit na dva večery', (close) => h('div', { class: 'move-sheet' }, otherwise(other, days, async (free) => {
    done = await cook(free);
    close();
  })));
  return done;
}

/** The dinner of `day` is cooked for that evening only; the other one has none then. */
export async function cookOnce(day) {
  const answer = await post('/once', { cooked: shown(day), again: day.again });
  return changed(`${onDay(day.again)} zatím nic`, { ...answer, moved: [] });
}

/** Moves the dinner of `day`. */
export async function openMove(day, today) {
  const days = (await daysAround(day.date, today)).filter(({ date }) => date !== day.date && isGoodFor(day, date));
  const free = days.find((other) => other.date > day.date && isFree(other));
  const name = tied(day.meal.name);
  let done = null;
  await sheet('Přesunout večeři', (close) => {
    const move = async (to, nobodyCooks) => {
      const answer = await post('/move', { from: shown(day), to: shown(to), nobody_cooks: nobodyCooks });
      const says = `${name}: ${onDay(to.date)}${by(moveOf(day, answer)?.people)}`;
      done = changed(says, day.cooked_on ? { ...answer, moved: [] } : answer);
      close();
    };
    const says = (other) => (other.date === day.again ? 'oba večery později: ' : 'prohodit: ');
    return h('div', { class: 'move-sheet' },
      h('p', {}, h('b', {}, name), day.again && `, ${alsoOn(day.again)}`),
      free && h('button', { type: 'button', class: 'primary', onclick: () => move(free, true) },
        h('span', { class: 'two-rows' },
          `${day.date === today ? 'Dnes' : 'Ten den'} nevaříme`, h('small', {}, `přesunout ${onDay(free.date)}${meatlessNote(free)}`))),
      h('ul', { class: 'moves' }, days.map((other) => dayRow(other, () => move(other, false), says(other)))));
  });
  return done;
}
