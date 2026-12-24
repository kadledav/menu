// A planned dinner goes to another day, on a sheet: nobody cooks and it waits for
// the next free day, or two days change places.

import { get, post } from '../api.js';
import { h, notice, sheet } from '../dom.js';
import { addDays, dayMonth, mondayOf, onDay, shortDay, tied, weekday } from '../format.js';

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

/** Moves the dinner of `day`. Says whether it was moved. */
export async function openMove(day, today) {
  const days = (await daysAround(day.date, today)).filter(({ date }) => date !== day.date);
  const free = days.find((other) => other.date > day.date && !other.meal && other.who !== 'nobody');
  const name = tied(day.meal.name);
  let isMoved = false;
  await sheet('Přesunout večeři', (close) => {
    const move = async (to, nobodyCooks) => {
      const shown = ({ date, revision }) => ({ date, revision });
      await post('/move', { from: shown(day), to: shown(to), nobody_cooks: nobodyCooks });
      isMoved = true;
      close();
      notice(`${name}: ${onDay(to.date)}`);
    };
    const row = (other) => h('li', {}, h('button', { type: 'button', onclick: () => move(other, false) },
      h('span', { class: 'day', 'aria-label': weekday(other.date) }, shortDay(other.date), h('small', {}, ` ${dayMonth(other.date)}`)),
      other.meal ? h('span', {}, 'prohodit: ', tied(other.meal.name))
        : h('span', { class: 'free' }, other.who === 'nobody' ? 'nevaříme' : 'volno')));
    return h('div', { class: 'move-sheet' },
      h('p', {}, h('b', {}, name)),
      free && h('button', { type: 'button', class: 'primary', onclick: () => move(free, true) },
        h('span', { class: 'two-rows' },
          `${day.date === today ? 'Dnes' : 'Ten den'} nevaříme`, h('small', {}, `přesunout ${onDay(free.date)}`))),
      h('ul', { class: 'moves' }, days.map(row)));
  });
  return isMoved;
}
