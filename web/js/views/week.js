// The week as a menu: seven days, each with its meal.

import { get, post, put } from '../api.js';
import { choices, dotted, h, icon, notice, redraw, sheet } from '../dom.js';
import { TIME_LIMITS, WHO, addDays, dayMonth, forWhom, minutes, shortDay, tied, weekday } from '../format.js';
import { thumb } from '../photo.js';

/** Heading with arrows to the neighbouring weeks. */
export function weekHeader(title, address, monday, current) {
  const arrow = (days, label, image) =>
    h('a', { class: 'icon-button', href: `#/${address}/${addDays(monday, days)}`, 'aria-label': label }, icon(image));
  return h('header', { class: 'week-header' },
    h('div', {},
      h('h1', {}, title),
      h('p', { class: 'meta' }, `${dayMonth(monday)} – ${dayMonth(addDays(monday, 6))}`,
        monday !== current && [' · ', h('a', { href: `#/${address}` }, 'Tento týden')])),
    arrow(-7, 'Předchozí týden', 'previous'),
    arrow(7, 'Další týden', 'next'));
}

export async function week({ today, monday: current, meal_count: count }, asked) {
  const monday = asked ?? current;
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
        day.meal && h('small', {}, dotted(forWhom(day.who), minutes(day.meal.minutes)))),
      !past && h('button', { class: 'icon-button', 'data-focus': `edit-${day.date}`, 'aria-label': `Změnit ${weekday(day.date)}`, onclick: () => editDay(day) }, icon('edit')));
  };

  const draw = (fresh) => {
    days = fresh;
    redraw(list, days.map(row));
  };

  const editDay = async (day) => {
    const all = await get('/meals');
    await sheet(`${weekday(day.date)} ${dayMonth(day.date)}`, (close) => {
      let who = day.who;
      const pick = h('select', { id: 'pick' },
        h('option', { value: '' }, 'Zatím nic'),
        all.map((meal) => h('option', { value: meal.id, selected: meal.id === day.meal?.id }, meal.name)));
      // Meals already offered in this sheet, so that each tap brings a new one.
      let offered = [];
      const suggest = async () => {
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
        const meal = pick.value && who !== 'nobody' ? Number(pick.value) : null;
        await save(day, { who, meal_id: meal });
        close();
      };
      return h('form', { onsubmit: submit },
        choices({ name: 'who', legend: 'Kdo večeří?', options: WHO, value: who, onpick: (value) => { who = value; } }),
        h('label', { for: 'pick' }, 'Jídlo'),
        pick,
        h('div', { class: 'actions' },
          h('button', { class: 'primary' }, 'Uložit'),
          h('button', { type: 'button', onclick: suggest }, 'Navrhnout jiné')));
    });
    await reload();
  };

  const planWeek = async () => {
    await sheet('Naplánovat týden', (close) => {
      // A day when nobody cooks is decided too, only a change of the day can undo it.
      const ahead = days.filter((day) => day.date >= today && (day.meal || day.who !== 'nobody'))
        .map((day) => ({ date: day.date, who: day.who, revision: day.revision, planned: Boolean(day.meal) }));
      const asked = () => ahead.filter((day) => !day.planned || replan.checked);
      let limit = '60';
      const replan = h('input', { type: 'checkbox', onchange: () => update() });
      const home = h('input', { type: 'checkbox' });
      const rows = new Map(ahead.map((day) => [day, choices({
        name: `who-${day.date}`, legend: weekday(day.date), options: WHO, value: day.who,
        onpick: (value) => { day.who = value; },
      })]));
      const promise = h('p', {});
      const full = h('p', {}, 'Všechny dny už jsou naplánované.');
      const people = h('p', {}, 'Kdo bude večeřet?');
      const details = h('div', { class: 'fields' },
        choices({
          name: 'limit', legend: 'Kolik času je ve všední dny?', options: TIME_LIMITS, value: limit,
          onpick: (value) => { limit = value; },
        }),
        h('label', { class: 'check' }, home, h('span', {}, 'Vařit hlavně z toho, co je doma')),
        h('div', { class: 'actions' }, h('button', { class: 'primary' }, 'Naplánovat')));
      const update = () => {
        const shown = asked();
        for (const [day, row] of rows) row.hidden = !shown.includes(day);
        promise.textContent = replan.checked ? 'Dny, kdy se nevaří, zůstanou.' : 'Doplní se jen prázdné dny.';
        full.hidden = shown.length > 0;
        people.hidden = !shown.length;
        details.hidden = !shown.length;
      };
      update();
      const submit = async (event) => {
        event.preventDefault();
        const chosen = asked().map(({ date, who, revision }) => ({ date, who, revision }));
        draw(await post(`/week/${monday}`, {
          days: chosen, workday_minutes: limit ? Number(limit) : null, prefer_at_home: home.checked, replan: replan.checked,
        }));
        close();
      };
      return h('form', { onsubmit: submit },
        promise,
        ahead.some((day) => day.planned)
          && h('label', { class: 'check' }, replan, h('span', {}, 'Vybrat znovu i naplánovaná jídla')),
        full, people, [...rows.values()], details);
    });
  };

  draw(days);
  const over = addDays(monday, 6) < today;
  return h('section', {},
    weekHeader('Jídelníček', 'tyden', monday, current),
    list,
    count === 0 && h('p', {}, 'V seznamu zatím nejsou žádná jídla. ', h('a', { href: '#/jidla/seznam' }, 'Zapsat jídla')),
    !over && count > 0 && h('div', { class: 'actions' },
      h('button', { class: 'primary', onclick: planWeek }, 'Naplánovat týden'),
      h('a', { class: 'button', href: `#/nakup/${monday}` }, 'Nákupní seznam')));
}
