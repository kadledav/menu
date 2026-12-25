// The week as a menu: seven days, each with its meal.

import { get, post, put } from '../api.js';
import { dotted, h, icon, notice, redraw, sheet } from '../dom.js';
import { addDays, alsoOn, dayMonth, forWhom, fromDay, isWorkday, minutes, portions, shortDay, tied, weekday } from '../format.js';
import { thumb } from '../photo.js';
import { shop } from '../shop.js';
import { dropWalk, openWalk } from '../walk.js';
import { eatersField } from './eaters.js';
import { clashOf, sayMeatless } from './meatless.js';
import { changed, cookOnce, cookTwice, inOne, openMove } from './move.js';
import { mealSelect } from './offer.js';
import { openUncooked } from './uncooked.js';
import { takeLeftUndo, undoBar } from './undo.js';

/** So long somebody may remember that they did not cook; most food does not wait longer. */
const DAYS_BACK = 7;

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

/** A dinner of the past that was planned. */
const notHad = ({ uncooked_name: name, cooked_on: cooked }) => `${tied(name)}: ${cooked ? 'nejedlo' : 'nevařilo'}\u00a0se`;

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
      : h('span', { class: 'empty' }, day.is_uncooked ? notHad(day) : day.who === 'nobody' ? 'Nevaříme' : past ? 'Nic zapsaného' : 'Zatím nic');
    const isMeatless = day.is_meatless && day.who !== 'nobody';
    return h('li', { class: [past && 'past', day.date === today && 'today'].filter(Boolean).join(' ') },
      h('span', { class: 'day', 'aria-label': weekday(day.date) }, shortDay(day.date), h('small', {}, dayMonth(day.date))),
      day.meal ? thumb(day.meal) : h('span', { class: 'thumb none' }),
      h('div', { class: 'dish' }, name,
        (day.meal || day.portions || isMeatless) && h('small', {},
          dotted(day.cooked_on && fromDay(day.cooked_on), (day.meal || day.portions) && forWhom(day.who), day.portions && portions(day.portions),
            !day.cooked_on && minutes(day.meal?.minutes), day.again && alsoOn(day.again), isMeatless && !day.clash && 'bez masa'))),
      !past && h('button', { class: 'icon-button', 'data-focus': `edit-${day.date}`, 'aria-label': `Změnit ${weekday(day.date)}`, onclick: () => editDay(day) }, icon('edit')),
      past && (day.meal || day.is_uncooked) && day.date > addDays(today, -DAYS_BACK) && h('button', {
        class: 'icon-button', 'data-focus': `edit-${day.date}`, 'aria-label': `Co bylo ${weekday(day.date)}`, onclick: () => lookBack(day),
      }, icon('more')),
      !past && day.clash && h('div', { class: 'clash' },
        h('p', {}, clashOf(day)),
        h('button', { class: 'chip', 'data-focus': `clash-${day.date}`, onclick: () => editDay(day, { isOther: true }) }, 'Vybrat jiné')));
  };

  const draw = (fresh) => {
    days = fresh;
    redraw(list, days.map(row));
    redraw(actions, ways());
  };

  const lookBack = async ({ date }) => {
    await openUncooked(date, today);
    await reload();
  };

  /** With `isOther` another dinner is there from the start, to be agreed with. */
  const editDay = async (day, { isOther = false } = {}) => {
    const { element: pick } = await mealSelect(day.meal?.id, h('option', { value: '' }, 'Zatím nic'));
    // What to do once the sheet is gone, and what was done.
    let next = null;
    let done = null;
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
          date: day.date, who, max_minutes: null, prefer_at_home: false, is_meatless: eaters.isMeatless(),
          exclude: pick.value ? [...offered, Number(pick.value)] : offered,
        })).suggestion;
        let suggestion = await ask();
        if (!suggestion && offered.length) {
          offered = [];
          suggestion = await ask();
        }
        if (!suggestion) {
          notice(eaters.isMeatless() ? 'Jiné jídlo bez masa v\u00a0seznamu není.' : 'Jiné jídlo, které by se hodilo, v seznamu není.');
          return;
        }
        if (pick.value) offered.push(Number(pick.value));
        pick.value = String(suggestion.meal.id);
      };
      const submit = async (event) => {
        event.preventDefault();
        const who = eaters.who();
        const meal = pick.value && who !== 'nobody' ? Number(pick.value) : null;
        const portions = eaters.portions();
        const steps = [];
        const isMeatless = eaters.isMeatless();
        const isSaid = isMeatless !== day.is_meatless;
        if (!isSaid || who !== day.who || meal !== (day.meal?.id ?? null) || portions !== day.portions) {
          const answer = await save(day, { who, meal_id: meal, portions });
          if (answer.undo.length) steps.push(changed(`${weekday(day.date)}: změněno`, answer));
        }
        if (isSaid) steps.push(await sayMeatless(day.date, isMeatless, today));
        done = inOne(steps.filter(Boolean));
        close();
      };
      if (isOther) suggest();
      const goOn = (open) => () => {
        next = open;
        close();
      };
      const twice = day.meal && !day.cooked_on && h('button', { type: 'button', class: 'plain', onclick: goOn(day.again ? cookOnce : cookTwice) },
        day.again ? 'Uvařit jen na jeden den' : 'Uvařit i\u00a0na další den');
      return h('form', { onsubmit: submit },
        eaters.element,
        h('label', { for: 'pick' }, 'Jídlo'),
        pick,
        h('div', { class: 'actions' },
          h('button', { class: 'primary' }, 'Uložit'),
          h('button', { type: 'button', onclick: suggest }, 'Navrhnout jiné')),
        twice,
        day.meal && h('button', { type: 'button', class: 'plain', onclick: goOn(openMove) }, 'Přesunout na jiný den'));
    });
    if (next) done = await next(day, today);
    if (!done?.isWaiting) await reload();
    if (done) undo.show(done.says, done.undo);
  };

  const undo = undoBar(async (putBack) => {
    await putBack();
    await reload();
  });
  undo.element.classList.add('long');
  const before = takeLeftUndo();
  if (before) undo.show(before.says, before.undo);

  const over = addDays(monday, 6) < today;
  // One that nobody finished; it may be of another week.
  const unfinished = openWalk(today);
  const setup = `#/planovani${monday === current ? '' : `/${monday}`}`;
  const actions = h('div', { class: 'actions' });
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
    // The way back must not cover the buttons.
    !over && count > 0 ? h('div', { class: 'dock' }, undo.element, actions) : undo.element);
}
