// A planned dinner goes to another day, on a sheet: nobody cooks and it waits for
// the next free day, or two days change places. And a meal from the recipes, or one
// wanted tonight in place of the planned one, gets a day.

import { Conflict, get, post, put } from '../api.js';
import { h, notice, redraw, sheet } from '../dom.js';
import { addDays, dayMonth, mondayOf, onDay, shortDay, tied, weekday } from '../format.js';

/** Plans change by a few days, not by more. */
const DAYS_AHEAD = 7;

const NOT_PUT_BACK = 'Jídelníček mezitím změnil někdo jiný, proto se nic nevrátilo. Teď vidíte, co platí.';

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

const dayRow = (day, onclick, says) => h('li', {}, h('button', { type: 'button', onclick },
  h('span', { class: 'day', 'aria-label': weekday(day.date) }, shortDay(day.date), h('small', {}, ` ${dayMonth(day.date)}`)),
  day.meal ? h('span', {}, says, tied(day.meal.name))
    : h('span', { class: 'free' }, day.who === 'nobody' ? 'nevaříme' : 'volno')));

const isFree = (day) => !day.meal && day.who !== 'nobody';

/**
 * What to do with the dinner of `day` when another one takes its place: it goes away
 * only when somebody says where. `place` gets the free day it goes to, or nothing.
 */
function otherwise(day, days, place) {
  const free = days.find((next) => next.date > day.date && isFree(next)) ?? days.find(isFree);
  return [
    h('p', {}, `${onDay(day.date).replace('na', 'Na')} je v\u00a0plánu `, h('b', {}, tied(day.meal.name)), '. Co s\u00a0tím?'),
    free && h('button', { type: 'button', class: 'primary', onclick: () => place(free) }, `Přesunout ${onDay(free.date)}`),
    h('button', { type: 'button', onclick: () => place() }, 'Vyřadit z\u00a0plánu'),
  ];
}

/** Plans a meal for a day; one that is planned already moves instead. */
export async function openPlacing(meal, today) {
  const days = await daysAround(today, today);
  const planned = days.find((day) => day.meal?.id === meal.id);
  if (planned) {
    await openMove(planned, today);
    return;
  }
  const name = tied(meal.name);
  await sheet('Naplánovat', (close) => {
    const body = h('div', { class: 'move-sheet' });
    const place = async (day, otherTo) => {
      await post('/place', { meal_id: meal.id, on: shown(day), other_to: otherTo ? shown(otherTo) : null });
      close();
      notice(`${name}: ${onDay(day.date)}`);
    };
    const pick = (day) => (day.meal ? redraw(body, otherwise(day, days, (free) => place(day, free))) : place(day));
    body.append(
      h('p', {}, h('b', {}, name), meal.for_weekend && `, trvá ${meal.minutes} minut, hodí se spíš na víkend`),
      h('ul', { class: 'moves' }, days.map((day) => dayRow(day, () => pick(day), 'je tu: '))));
    return body;
  });
}

/**
 * Plans `meal` for today in place of the dinner of `day`. Answers what became of that
 * one and how to take it all back, or null when nobody said what to do with it.
 */
export async function openReplacing(day, meal, who) {
  const days = await daysAround(day.date, day.date);
  let done = null;
  await sheet('Změna plánu', (close) => h('div', { class: 'move-sheet' }, otherwise(day, days, async (free) => {
    await post('/place', { meal_id: meal.id, on: shown(day), other_to: free ? shown(free) : null, who });
    done = {
      says: `${tied(day.meal.name)}: ${free ? `přesunuto ${onDay(free.date)}` : 'vyřazeno z\u00a0plánu'}`,
      undo: () => putBack(day, meal, free),
    };
    close();
  })));
  return done;
}

/** The dinner of `day` is there again instead of `meal`, back from the day `free` it went to. */
async function putBack(day, meal, free) {
  const days = await daysAround(free?.date ?? day.date, day.date);
  const now = (date) => days.find((other) => other.date === date);
  const [here, there] = [now(day.date), free && now(free.date)];
  if ((here.meal && here.meal.id !== meal.id) || (there && there.meal?.id !== day.meal.id)) {
    throw new Conflict(NOT_PUT_BACK);
  }
  const { who, portions } = day;
  const emptied = await put(`/day/${day.date}`, { who, portions, meal_id: free ? null : day.meal.id, revision: here.revision });
  if (!free) return;
  // Moved, not only written down again: what was bought for it goes with it.
  await post('/move', { from: shown(there), to: shown(emptied), nobody_cooks: false });
  if (there.who === free.who && there.portions === free.portions) return;
  await put(`/day/${free.date}`, { who: free.who, portions: free.portions, meal_id: null, revision: there.revision + 1 });
}

/**
 * Tonight, the day `tonight`, gets the dinner of `other`, and that day the one of tonight,
 * if there is any. Answers what happened and how to take it back.
 */
export async function swapTonight(tonight, other) {
  await post('/move', { from: shown(other), to: shown(tonight), nobody_cooks: false });
  return {
    says: tonight.meal
      ? `${tied(tonight.meal.name)}: přesunuto ${onDay(other.date)}`
      : `${onDay(other.date).replace('na', 'Na')} teď není nic naplánované.`,
    undo: () => swapBack(tonight, other),
  };
}

async function swapBack(tonight, other) {
  const now = async () => {
    const days = await daysAround(other.date, tonight.date);
    return [tonight, other].map(({ date }) => days.find((day) => day.date === date));
  };
  const [here, there] = await now();
  if (here.meal?.id !== other.meal.id || there.meal?.id !== tonight.meal?.id) throw new Conflict(NOT_PUT_BACK);
  await post('/move', { from: shown(here), to: shown(there), nobody_cooks: false });
  // The people came with the dinner to an evening nobody had said anything about.
  const after = await now();
  for (const [index, { who, portions }] of [tonight, other].entries()) {
    const day = after[index];
    if (day.who === who && day.portions === portions) continue;
    await put(`/day/${day.date}`, { who, portions, meal_id: day.meal?.id ?? null, revision: day.revision });
  }
}

/** Moves the dinner of `day`. Says whether it was moved. */
export async function openMove(day, today) {
  const days = (await daysAround(day.date, today)).filter(({ date }) => date !== day.date);
  const free = days.find((other) => other.date > day.date && isFree(other));
  const name = tied(day.meal.name);
  let isMoved = false;
  await sheet('Přesunout večeři', (close) => {
    const move = async (to, nobodyCooks) => {
      await post('/move', { from: shown(day), to: shown(to), nobody_cooks: nobodyCooks });
      isMoved = true;
      close();
      notice(`${name}: ${onDay(to.date)}`);
    };
    return h('div', { class: 'move-sheet' },
      h('p', {}, h('b', {}, name)),
      free && h('button', { type: 'button', class: 'primary', onclick: () => move(free, true) },
        h('span', { class: 'two-rows' },
          `${day.date === today ? 'Dnes' : 'Ten den'} nevaříme`, h('small', {}, `přesunout ${onDay(free.date)}`))),
      h('ul', { class: 'moves' }, days.map((other) => dayRow(other, () => move(other, false), 'prohodit: '))));
  });
  return isMoved;
}
