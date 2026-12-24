// The week as a menu: seven days, each with its meal.

import { get, post, put } from '../api.js';
import { dotted, h, icon, notice, redraw, sheet } from '../dom.js';
import { addDays, dayMonth, forWhom, isWorkday, minutes, portions, shortDay, tied, weekday } from '../format.js';
import { thumb } from '../photo.js';
import { shop } from '../shop.js';
import { dropWalk, openWalk } from '../walk.js';
import { eatersField } from './eaters.js';
import { openMove } from './move.js';
import { mealSelect } from './offer.js';

/** Heading with arrows to the neighbouring weeks. */
export function weekHeader(title, address, monday, current) {
  const arrow = (days, label, image) =>
    h('a', { class: 'icon-button', href: `#/${address}/${addDays(monday, days)}`, 'aria-label': label }, icon(image));
  return h('header', { class: 'week-header' },
    h('div', {},
      h('h1', {}, title),
      h('p', { class: 'meta' }, `${dayMonth(monday)} – ${dayMonth(addDays(monday, 6))}`),
      monday !== current && h('p', { class: 'back' }, h('a', { href: `#/${address}/${current}` }, 'Zpět na tento týden'))),
    arrow(-7, 'Předchozí týden', 'previous'),
    arrow(7, 'Další týden', 'next'));
}

export const noMeals = () => h('p', {},
  'V seznamu zatím nejsou žádná jídla. ', h('a', { href: '#/jidla/seznam' }, 'Zapsat jídla'));

export async function week(start, asked) {
  const { today, monday: current, meal_count: count } = start;
  const monday = asked ?? start.week;
  const list = h('ol', { class: 'week' });
  const save = (day, change) => put(`/day/${day.date}`, {
    who: day.who, revision: day.revision, ...change,
  });
  const reload = async () => draw(await get(`/week/${monday}`));
  let days = await get(`/week/${monday}`);

  const row = (day) => {
    const past = day.date < today;
    const name = day.meal
      ? h('a', { href: `#/jidla/${day.meal.id}/${day.who}/${day.date}` }, tied(day.meal.name))
      : h('span', { class: 'empty' }, day.who === 'nobody' ? 'Nevaříme' : past ? 'Nic zapsaného' : 'Zatím nic');
    return h('li', { class: [past && 'past', day.date === today && 'today'].filter(Boolean).join(' ') },
      h('span', { class: 'day', 'aria-label': weekday(day.date) }, shortDay(day.date), h('small', {}, dayMonth(day.date))),
      day.meal ? thumb(day.meal) : h('span', { class: 'thumb none' }),
      h('div', { class: 'dish' }, name,
        (day.meal || day.portions) && h('small', {},
          dotted(forWhom(day.who), day.portions && portions(day.portions), minutes(day.meal?.minutes)))),
      !past && h('button', { class: 'icon-button', 'data-focus': `edit-${day.date}`, 'aria-label': `Změnit ${weekday(day.date)}`, onclick: () => editDay(day) }, icon('edit')));
  };

  const draw = (fresh) => {
    days = fresh;
    redraw(list, days.map(row));
    redraw(dock, ways());
  };

  const editDay = async (day) => {
    const { element: pick } = await mealSelect(day.meal?.id, h('option', { value: '' }, 'Zatím nic'));
    let isMoving = false;
    await sheet(`${weekday(day.date)} ${dayMonth(day.date)}`, (close) => {
      const eaters = eatersField(day, start);
      // Meals already offered in this sheet, so that each tap brings a new one.
      let offered = [];
      const suggest = async () => {
        const who = eaters.who();
        if (who === 'nobody') {
          notice('Když se nevaří, není co navrhovat.');
          return;
        }
        const ask = async () => (await post('/suggest', {
          date: day.date, who, max_minutes: null, prefer_at_home: false,
          exclude: pick.value ? [...offered, Number(pick.value)] : offered,
        })).suggestion;
        let suggestion = await ask();
        if (!suggestion && offered.length) {
          offered = [];
          suggestion = await ask();
        }
        if (!suggestion) {
          notice('Jiné jídlo, které by se hodilo, v seznamu není.');
          return;
        }
        if (pick.value) offered.push(Number(pick.value));
        pick.value = String(suggestion.meal.id);
      };
      const submit = async (event) => {
        event.preventDefault();
        const who = eaters.who();
        const meal = pick.value && who !== 'nobody' ? Number(pick.value) : null;
        await save(day, { who, meal_id: meal, portions: eaters.portions() });
        close();
      };
      const move = () => {
        isMoving = true;
        close();
      };
      return h('form', { onsubmit: submit },
        eaters.element,
        h('label', { for: 'pick' }, 'Jídlo'),
        pick,
        h('div', { class: 'actions' },
          h('button', { class: 'primary' }, 'Uložit'),
          h('button', { type: 'button', onclick: suggest }, 'Navrhnout jiné')),
        day.meal && h('button', { type: 'button', class: 'plain', onclick: move }, 'Přesunout na jiný den'));
    });
    if (isMoving) await openMove(day, today);
    await reload();
  };

  const over = addDays(monday, 6) < today;
  // One that nobody finished; it may be of another week.
  const unfinished = openWalk(today);
  const setup = `#/planovani${monday === current ? '' : `/${monday}`}`;
  const dock = h('div', { class: 'actions dock' });
  /** Planning first, or the shopping once most of the working days ahead are planned. */
  const ways = () => {
    const ahead = days.filter(({ date }) => date >= today);
    const dinners = ahead.filter(({ meal }) => meal).length;
    const isPlanned = !unfinished && dinners > ahead.filter((day) => isWorkday(day.date) && !day.meal && day.who !== 'nobody').length;
    const plan = h('a', { class: isPlanned ? 'button' : 'button primary', href: unfinished ? '#/planovani' : setup },
      unfinished ? 'Pokračovat v plánování' : 'Naplánovat týden');
    const list = h('a', {
      class: isPlanned ? 'button primary' : 'button', href: `#/nakup/${monday}`, onclick: () => shop.open(monday, today),
    }, 'Nákupní seznam');
    return isPlanned ? [list, plan] : [plan, list];
  };
  draw(days);
  return h('section', {},
    weekHeader('Jídelníček', 'tyden', monday, current),
    list,
    count === 0 && noMeals(),
    !over && count > 0 && unfinished && h('p', { class: 'again' },
      h('a', { href: setup, onclick: dropWalk }, 'Začít plánovat znovu')),
    !over && count > 0 && dock);
}
