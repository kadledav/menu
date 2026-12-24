// Tonight: a few questions, then one meal at a time until somebody agrees.

import { get, post, put } from '../api.js';
import { dotted, h, redraw } from '../dom.js';
import { TIME_LIMITS, dayMonth, fewNames, forWhom, minutes, portions, tied, weekday } from '../format.js';
import { photo } from '../photo.js';
import { openMove } from './move.js';
import { notForKids, offerPlate, refuse, takeBack, undoButton } from './offer.js';
import { recipeBody } from './recipe.js';

const QUESTIONS = [
  { key: 'who', ask: 'Kdo dnes večeří?', options: [['two', 'My dva'], ['family', 'Celá rodina'], ['nobody', 'Nevaříme']] },
  { key: 'time', ask: 'Kolik je času na vaření?', options: TIME_LIMITS },
  { key: 'home', ask: 'Vařit hlavně z toho, co je doma?', options: [['yes', 'Ano'], ['no', 'Nemusí být']] },
];

const CHIPS = { time: { '': 'Na čase nezáleží' }, home: { use_up: 'Hlavně spotřebovat', yes: 'Z toho, co je doma', no: 'Klidně dokoupit' } };

export async function tonight({ today, monday, meal_count: count }) {
  const load = async () => (await get(`/week/${monday}`)).find((item) => item.date === today);
  let day = await load();
  const body = h('div', { class: 'tonight' });
  const answers = {};
  let refused = [];
  // Answers to the offers that can be taken back, the last one at the end.
  let undo = [];

  const showPlanned = async (id, who) => {
    const recipe = await get(`/meals/${id}?who=${who}`);
    // Takes the focus, so that the meal is read out before the buttons.
    redraw(body,
      h('div', { class: recipe.photo ? 'plate served' : 'plate', tabindex: -1, 'data-autofocus': true },
        photo(recipe),
        h('h1', {}, tied(recipe.name)),
        h('p', { class: 'meta' }, dotted(minutes(recipe.minutes), forWhom(who), day.portions && portions(day.portions)))),
      h('div', { class: 'actions three' },
        h('button', { onclick: restart }, 'Něco jiného'),
        h('button', { onclick: move }, 'Přesunout'),
        h('a', { class: 'button', href: `#/jidla/${id}/upravit` }, 'Upravit')),
      recipeBody(recipe));
  };

  const move = async () => {
    if (!await openMove(day, today)) return;
    day = await load();
    await showDay();
    scrollTo(0, 0);
  };

  const showNobody = () => redraw(body,
    h('div', { class: 'plate' }, h('h1', {}, 'Dnes se nevaří'), h('p', { class: 'meta' }, 'Dnes má kuchyň volno.')),
    h('button', { onclick: restart }, 'Přece jen něco vybrat'));

  const save = async (who, meal) => {
    const kept = who === day.who ? day.portions : null;
    day = await put(`/day/${today}`, { who, meal_id: meal, revision: day.revision, portions: kept });
  };

  const answer = async (key, value) => {
    answers[key] = value;
    forget();
    if (key === 'who' && value === 'nobody') {
      await save('nobody', null);
      showNobody();
    } else {
      await step();
    }
  };

  const forget = () => {
    refused = [];
    undo = [];
  };

  const reopen = (key) => {
    const from = QUESTIONS.findIndex((question) => question.key === key);
    for (const question of QUESTIONS.slice(from)) delete answers[question.key];
    return step();
  };

  /** Answers given so far; tapping one asks it again. */
  const given = () => h('p', { class: 'given' }, QUESTIONS
    .filter(({ key }) => answers[key] != null)
    .map(({ key, ask, options }) => {
      // "Ano" or "Je to jedno" say nothing once the question is gone.
      const chip = CHIPS[key]?.[answers[key]];
      const label = options.find(([value]) => value === answers[key])?.[1] ?? chip;
      return h('button', { class: 'chip', 'aria-label': `${ask} ${label}. Změnit`, onclick: () => reopen(key) }, chip ?? label);
    }));

  const step = async () => {
    const question = QUESTIONS.find(({ key }) => !(key in answers));
    const options = question?.key === 'home' ? await homeOptions() : question?.options;
    // With nothing at home there is nothing to ask about.
    if (question && !options.length) answers[question.key] = null;
    else if (question) {
      redraw(body, given(),
        h('h1', {}, tied(question.ask)),
        h('div', { class: 'answers' }, options.map(([value, label], index) =>
          h('button', { 'data-autofocus': index === 0, onclick: () => answer(question.key, value) }, label))));
      return;
    }
    const { suggestion } = await post('/suggest', {
      date: today,
      who: answers.who,
      max_minutes: answers.time ? Number(answers.time) : null,
      prefer_at_home: answers.home === 'yes',
      use_up: answers.home === 'use_up',
      exclude: refused,
    });
    redraw(body, given(), suggestion ? offer(suggestion) : nothingLeft());
  };

  /** Turns the offer down in a way that can be taken back, and brings the next one. */
  const turnDown = async (shown, say) => {
    // Already said when only the next offer did not come the last time.
    if (undo.at(-1)?.offer.meal.id !== shown.meal.id) {
      const said = await say(shown);
      undo.push(said);
      if (said.kind === 'refused') refused.push(shown.meal.id);
    }
    await step();
  };

  const undoLast = async () => {
    const shown = await takeBack(undo.at(-1));
    undo.pop();
    refused = refused.filter((id) => id !== shown.meal.id);
    redraw(body, given(), offer(shown));
  };

  const more = (...buttons) => h('div', { class: 'more' }, undo.length > 0 && undoButton(undo.at(-1), undoLast), buttons);

  const offer = (shown) => h('div', { class: 'deal' },
    offerPlate(shown),
    h('div', { class: 'actions' },
      h('button', {
        class: 'primary', 'data-focus': 'accept', 'data-autofocus': true,
        onclick: async () => {
          await save(answers.who, shown.meal.id);
          await showPlanned(shown.meal.id, answers.who);
          scrollTo(0, 0);
        },
      }, 'Dáme si to'),
      h('button', {
        'data-focus': 'accept-other', onclick: () => turnDown(shown, (meal) => refuse(meal, 'tonight')),
      }, 'Něco jiného')),
    more(answers.who === 'family' && h('button', {
      class: 'chip', 'data-focus': 'kids', onclick: () => turnDown(shown, notForKids),
    }, 'Děti to nejedí')));

  const nothingLeft = () => h('div', {},
    h('div', { class: 'plate' },
      h('h1', {}, refused.length ? 'Další takové jídlo už v seznamu není.' : 'Nic takového v seznamu není'),
      h('p', { class: 'meta' }, 'Klepnutím nahoře změníš odpověď.')),
    refused.length > 0 && h('button', { onclick: () => { forget(); return step(); } }, 'Projít je znovu'),
    more());

  const restart = () => {
    for (const { key } of QUESTIONS) delete answers[key];
    forget();
    return step();
  };

  const showDay = async () => {
    if (day.meal) await showPlanned(day.meal.id, day.who);
    else if (day.who === 'nobody') showNobody();
    else if (count === 0) redraw(body, firstSteps());
    else await restart();
  };
  await showDay();

  return h('section', {}, h('p', { class: 'date' }, `${weekday(today)} ${dayMonth(today)}`), body);
}

/** Answers to the question about food at home; none when there is no food. */
async function homeOptions() {
  const foods = (await get('/pantry')).filter((food) => !food.likely_gone);
  const marked = foods.filter((food) => food.use_up).map((food) => food.name);
  if (!foods.length) return [];
  return [
    ...(marked.length ? [['use_up', `Hlavně spotřebovat: ${fewNames(marked, 3)}`]] : []),
    ['yes', 'Ano'], ['no', 'Nemusí být'],
  ];
}

const firstSteps = () => h('div', {},
  h('h1', {}, 'Co doma vaříte?'),
  h('p', {}, 'Vybírá se jen z vašich jídel. Pro začátek stačí názvy, recepty se dají doplnit později.'),
  h('div', { class: 'actions' },
    h('a', { class: 'button primary', href: '#/jidla/seznam' }, 'Zapsat jídla')));
