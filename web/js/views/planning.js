// Planning a week: what to plan, then one day after another, then the overview.

import { Conflict, get, post } from '../api.js';
import { choices, h, notice, redraw } from '../dom.js';
import { EATERS, TIME_LIMITS, addDays, dayMonth, daysAsObject, shortDay, tied, weekday } from '../format.js';
import { dropWalk, keepWalk, newWalk, openWalk, review, whatChanged } from '../walk.js';
import { doublesOf, sayDoubles } from './doubles.js';
import { changed } from './move.js';
import { leaveUndo } from './undo.js';
import { walkScreen } from './walk.js';
import { noMeals } from './week.js';

export async function planning({ today, meal_count: count }, asked) {
  if (!count) return h('section', {}, h('h1', {}, 'Naplánovat týden'), noMeals());
  const body = h('section', { class: 'planning' });
  const showSetup = async (walk) => {
    const setup = await get(`/planning${asked ? `?week=${asked}` : ''}`);
    redraw(body, setupForm(setup, walk, (next) => {
      keepWalk(next, today);
      return showWalk(next);
    }));
    scrollTo(0, 0);
  };
  const showWalk = walkScreen({ body, today, showSetup });

  const unfinished = openWalk(today);
  const found = unfinished && await review(unfinished);
  if (!found?.walk.days.length) {
    dropWalk();
    await showSetup(null);
    return body;
  }
  keepWalk(found.walk, today);
  await showWalk(found.walk);
  const news = whatChanged(found);
  if (news) notice(news);
  return body;
}

/** What to plan; everything is answered beforehand. `earlier` is a walk being changed. */
function setupForm({ monday: first, weeks, has_tips: hasTips, workday_minutes: usualMinutes }, earlier, begin) {
  let monday = earlier?.monday ?? first;
  let limit = String((earlier ? earlier.workday_minutes : usualMinutes) ?? '');
  let fresh = earlier?.new_dishes ?? false;
  const home = h('input', { type: 'checkbox', checked: earlier?.prefer_at_home });
  const list = h('ul', { class: 'setup-days' });
  const full = h('p', { class: 'meta' }, 'Všechny dny už jsou rozhodnuté. Klepnutím vyberete den znovu.');
  const go = h('button', { class: 'primary' }, 'Začít');
  const quick = h('button', { type: 'button', onclick: () => planAtOnce() }, 'Naplánovat rovnou');

  // What is ticked, by day; a change of the week and back keeps it.
  const picked = new Map(weeks.flatMap((week) => week.days.map((day) => {
    const isEarlier = earlier?.monday === week.monday;
    const before = isEarlier && earlier.days.find(({ date }) => date === day.date);
    return [day.date, {
      day, on: isEarlier ? Boolean(before) : day.chosen, who: before ? before.who : day.eaters,
    }];
  })));
  const days = () => weeks.find((week) => week.monday === monday).days.map((day) => picked.get(day.date))
    .filter(({ day }) => !day.past);
  const chosen = () => days().filter(({ on }) => on);

  const row = (item) => {
    const { day } = item;
    const planned = day.meal ? tied(day.meal.name) : day.who === 'nobody' && 'nevaříme';
    const now = [planned, day.is_meatless && 'bez masa'].filter(Boolean).join(', ');
    const who = choices({
      name: `who-${day.date}`, legend: `Kdo večeří, ${weekday(day.date)}`, options: EATERS, value: item.who,
      onpick: (value) => { item.who = value; },
    });
    who.hidden = !item.on;
    const box = h('input', {
      type: 'checkbox', checked: item.on,
      onchange: () => {
        item.on = box.checked;
        who.hidden = !item.on;
        update();
      },
    });
    return h('li', {},
      h('label', { class: 'check' }, box,
        h('span', { class: 'setup-day' },
          h('span', {}, h('b', {}, shortDay(day.date)), ` ${dayMonth(day.date)}`),
          now && h('small', {}, now))),
      who);
  };
  const update = () => {
    const none = !chosen().length;
    full.hidden = !none || days().some(({ day }) => !day.meal && day.who !== 'nobody');
    go.disabled = none;
    quick.disabled = none;
  };
  const draw = () => {
    list.replaceChildren(...days().map(row));
    update();
  };

  const options = () => ({
    workday_minutes: limit ? Number(limit) : null, prefer_at_home: home.checked, new_dishes: fresh,
  });
  const remember = () => post('/planning/start', {
    monday, days: chosen().map(({ day, who }) => ({ date: day.date, who })), workday_minutes: options().workday_minutes,
  });
  const submit = async (event) => {
    event.preventDefault();
    await remember();
    await begin(newWalk({
      monday, days: chosen(), options: options(), earlier: earlier?.monday === monday ? earlier : null,
    }));
  };
  const planAtOnce = async () => {
    await remember();
    try {
      const answer = await post(`/week/${monday}`, {
        days: chosen().map(({ day, who }) => ({ date: day.date, who, revision: day.revision })),
        ...options(), replan: true,
      });
      dropWalk();
      // Better none than one with meat, and nobody should find out in the evening.
      const isPicked = (date) => chosen().some(({ day }) => day.date === date);
      const empty = answer.days.filter((day) => day.is_meatless && !day.meal && isPicked(day.date));
      const says = [
        'Týden je naplánovaný.',
        empty.length && `Jídlo bez masa se nenašlo na ${daysAsObject(empty.map(({ date }) => date))}.`,
        ...sayDoubles(doublesOf(answer.days, isPicked)),
      ];
      leaveUndo(changed(says.filter(Boolean).join(' '), answer));
    } catch (error) {
      if (!(error instanceof Conflict)) throw error;
      // Maybe it was this very request, and only its answer got lost before.
      notice('Jídelníček se mezitím změnil. Takhle vypadá teď.');
    }
    location.hash = `#/tyden/${monday}`;
  };

  let isMoreOpen = limit !== '' || home.checked;
  draw();
  return h('form', { class: 'setup', onsubmit: submit },
    h('h1', {}, 'Naplánovat týden'),
    choices({
      name: 'week', legend: 'Který týden?', value: monday,
      options: weeks.map((week, index) => [week.monday, h('span', { class: 'two-lines' },
        ['Tento', 'Příští'][index] ?? 'Další',
        h('small', {}, `${dayMonth(week.monday)} – ${dayMonth(addDays(week.monday, 6))}`))]),
      onpick: (value) => { monday = value; draw(); },
    }),
    full,
    list,
    hasTips && choices({
      name: 'fresh', legend: 'Z čeho vybírat?', value: fresh ? 'yes' : 'no',
      options: [['no', 'Jen naše jídla'], ['yes', 'Přidat i něco nového']],
      onpick: (value) => { fresh = value === 'yes'; },
    }),
    h('details', { open: isMoreOpen, ontoggle: ({ target }) => {
      // It opens under the buttons at the bottom. Nobody tapped when it starts open.
      if (target.open && !isMoreOpen) target.scrollIntoView({ block: 'center' });
      isMoreOpen = target.open;
    } },
      h('summary', {}, 'Čas a co je doma'),
      choices({
        name: 'limit', legend: 'Kolik času je ve všední dny?', options: TIME_LIMITS, value: limit,
        onpick: (value) => { limit = value; },
      }),
      h('label', { class: 'check' }, home, h('span', {}, 'Vařit hlavně z toho, co je doma'))),
    h('div', { class: 'actions dock' }, go, quick));
}
