// Tonight: the planned dinner, or one offer at a time until somebody agrees. What
// the offers go by is guessed and can be changed; nothing has to be answered.

import { ApiError, get, post, put } from '../api.js';
import { startedDish } from '../cooking.js';
import { dotted, h, hasUnsavedInput, icon, notice, redraw, sheet } from '../dom.js';
import { dropEvening, keepEvening, knownEvening } from '../evening.js';
import { TIME_LIMITS, dayMonth, fewNames, forWhom, minutes, portions, tied, todayHere, weekday } from '../format.js';
import { photo } from '../photo.js';
import { shop } from '../shop.js';
import { waysBack } from '../ways.js';
import { cookLink, goOnLink, otherTimes } from './cooking.js';
import { eatersField } from './eaters.js';
import { openMove, openReplacing, swapTonight } from './move.js';
import { notForKids, offerPlate, refuse, takeBack, undoButton } from './offer.js';
import { questionLine } from './question.js';
import { recipeBody } from './recipe.js';
import { swapChoice } from './swap.js';

const QUESTIONS = [
  { key: 'who', ask: 'Kdo dnes večeří?', options: [['two', 'My dva'], ['family', 'Celá rodina']] },
  { key: 'time', ask: 'Kolik je času na vaření?', options: TIME_LIMITS },
  { key: 'home', ask: 'Vařit hlavně z toho, co je doma?', options: [['yes', 'Ano'], ['no', 'Nemusí být']] },
];

const CHIPS = { time: { '': 'Na čase nezáleží' }, home: { use_up: 'Hlavně spotřebovat', yes: 'Z toho, co je doma', no: 'Klidně dokoupit' } };

/** Looks whether the dinner on the screen is still the one of today; set by the screen. */
let lookAgain = async () => {};

/** To be called when somebody comes back to the page. */
export const tonightAgain = () => lookAgain();

/** Sends what waits in the phone, and says so when the server refused some of it. */
async function sendWaiting() {
  if (shop.isWaiting()) await shop.sync();
  const [refused] = shop.takeRefused();
  if (refused) notice(refused);
}

export async function tonight(start) {
  const { today, monday, meal_count: count } = start;
  // What waits here may be the answer to the question of today.
  await sendWaiting();
  const { day: shownDay, eaters, question: asked, max_minutes: usualTime } = await get('/today');
  let day = shownDay;
  const body = h('div', { class: 'tonight' });
  const answers = {};
  let refused = [];
  // Answers to the offers that can be taken back, the last one at the end.
  let undo = [];
  const ways = waysBack();
  // What became of the dinner that was planned before the one of now, and the
  // revision of the day it is true for.
  let replaced = null;
  // The recipe on the screen.
  let recipe = null;
  // Marked food and whether there is any, for the question about it.
  let atHome = [];
  // Is something offered on the screen, and how is that drawn again? It changes with the
  // food to be used up.
  let isOffering = false;
  let offerAgain = null;
  let question = null;
  let line = null;
  const askAbout = (now) => {
    question = now;
    line = now && questionLine(now, async (isLacking) => {
      if (isOffering) await offerAgain();
      else if (isLacking) await redrawDay();
    }, ways);
  };
  askAbout(asked);

  /** After a change of the plan: it may leave food to be used up, or take it again. */
  /** How yesterday was can wait until tonight is settled; food that was left cannot. */
  const urgentLine = () => question?.kind === 'left' && line;

  const load = async () => {
    const now = await get('/today');
    day = now.day;
    if (!day.meal) dropEvening();
    // How the dinner was stays there, also when it was just answered.
    if ([question, now.question].some((one) => one?.kind === 'left')) askAbout(now.question);
  };

  const recipeOf = ({ meal, who }) => `/meals/${meal.id}?who=${who}&date=${today}`;

  const showPlanned = async () => {
    isOffering = false;
    const { id } = day.meal;
    recipe = await get(recipeOf(day));
    keepEvening({ date: today, who: day.who, recipe });
    // Takes the focus, so that the meal is read out before the buttons.
    redraw(body,
      otherTimes(id),
      h('div', { class: recipe.photo ? 'plate planned served' : 'plate planned', tabindex: -1, 'data-autofocus': true },
        photo(recipe),
        h('h1', {}, tied(recipe.name)),
        h('button', { class: 'eaters', 'aria-label': `${forWhom(day.who)}, ${portions(recipe.portions)}. Změnit`, onclick: changeEaters },
          dotted(forWhom(day.who), portions(recipe.portions)), icon('edit')),
        recipe.minutes && h('p', { class: 'meta' }, minutes(recipe.minutes)),
        recipe.missing.length > 0 && h('p', { class: 'lacking' },
          h('a', { href: `#/nakup/${monday}`, onclick: () => shop.open(monday, today) }, `Chybí: ${fewNames(recipe.missing, 3)}`))),
      cookLink(recipe, day.who, today),
      h('div', { class: 'quiet' },
        h('button', { class: 'button', onclick: chooseAnother }, 'Něco jiného'),
        h('button', { class: 'button', onclick: move }, 'Přesunout')),
      replaced?.revision === day.revision && replaced.line,
      line,
      recipeBody(recipe),
      h('p', {}, h('a', { href: `#/jidla/${id}/upravit` }, 'Upravit recept')));
  };

  const changeEaters = async () => {
    let isChanged = false;
    await sheet('Dnešní večeře', (close) => {
      const field = eatersField(day, start);
      const submit = async (event) => {
        event.preventDefault();
        const who = field.who();
        day = await put(`/day/${today}`, {
          who, meal_id: who === 'nobody' ? null : day.meal.id, revision: day.revision, portions: field.portions(),
        });
        isChanged = true;
        close();
      };
      return h('form', { onsubmit: submit }, field.element,
        h('div', { class: 'actions' }, h('button', { class: 'primary' }, 'Uložit')));
    });
    if (!isChanged) return;
    await load();
    await showDay();
  };

  const move = async () => {
    if (!await openMove(day, today)) return;
    await load();
    await showDay();
    scrollTo(0, 0);
  };

  const showNobody = () => {
    isOffering = false;
    redraw(body,
      otherTimes(),
      h('div', { class: 'plate' }, h('h1', {}, 'Dnes se nevaří')),
      h('button', { class: 'wide', onclick: choose }, 'Přece jen něco vybrat'),
      line);
  };

  const save = async (who, meal) => {
    const kept = who === day.who ? day.portions : null;
    day = await put(`/day/${today}`, { who, meal_id: meal, revision: day.revision, portions: kept });
    await load();
  };

  const cookNothing = async () => {
    await save('nobody', null);
    showNobody();
  };

  /** Agrees with the offer. A dinner that is planned already does not go away without a word. */
  const agree = async (meal) => {
    if (day.meal) {
      const done = await openReplacing(day, meal, answers.who);
      if (!done) return;
      await load();
      replaced = { line: replacedLine(done), revision: day.revision };
    } else await save(answers.who, meal.id);
    await showPlanned();
    scrollTo(0, 0);
  };
  const replacedLine = ({ says, undo: putBack }) => h('div', { class: 'question' },
    h('p', { role: 'status' }, says),
    h('div', {}, ways.add(h('button', {
      class: 'chip small', 'aria-label': 'Vrátit původní plán',
      onclick: async () => {
        await putBack();
        await load();
        await showDay();
        scrollTo(0, 0);
      },
    }, 'Vrátit'))));

  const forget = () => {
    refused = [];
    undo = [];
  };

  /** What the offers go by; tapping one asks about it. */
  const given = () => h('p', { class: 'given' }, QUESTIONS
    .filter(({ key }) => key !== 'home' || atHome.length)
    .map((asked) => {
      const { key, ask: text, options } = asked;
      // "Ano" or "Je to jedno" say nothing without the question.
      const label = CHIPS[key]?.[answers[key]] ?? options.find(([value]) => value === answers[key])?.[1] ?? `Do ${minutes(answers.time)}`;
      return h('button', { class: 'chip', 'aria-label': `${text} ${label}. Změnit`, onclick: () => ask(asked) }, label);
    }));

  const ask = ({ key, ask: text, options }) => redraw(body,
    h('h1', {}, tied(text)),
    h('div', { class: 'answers' }, (key === 'home' ? homeOptions(atHome) : options).map(([value, label]) =>
      h('button', {
        class: value === answers[key] ? 'primary' : null, 'data-autofocus': value === answers[key],
        onclick: () => {
          answers[key] = value;
          forget();
          return step();
        },
      }, label))));

  const step = async () => {
    const exclude = day.meal ? [...refused, day.meal.id] : refused;
    const { suggestion } = await post('/suggest', {
      date: today,
      who: answers.who,
      max_minutes: answers.time ? Number(answers.time) : null,
      prefer_at_home: answers.home === 'yes',
      use_up: answers.home === 'use_up',
      exclude,
    });
    redraw(body, otherTimes(), given(), suggestion ? offer(suggestion) : nothingLeft(), urgentLine());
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
    redraw(body, otherTimes(), given(), offer(shown), urgentLine());
  };

  const more = (...buttons) => h('div', { class: 'more' },
    undo.length > 0 && ways.add(undoButton(undo.at(-1), undoLast)),
    buttons, leave());
  const leave = () => (day.meal
    ? h('button', { class: 'chip', onclick: showDay }, 'Nechat, jak je')
    : h('button', { class: 'chip', onclick: cookNothing }, 'Nevaříme'));

  const offer = (shown) => h('div', { class: 'deal' },
    offerPlate(shown),
    h('div', { class: 'actions' },
      h('button', {
        class: 'primary', 'data-focus': 'accept', 'data-autofocus': true,
        onclick: () => agree(shown.meal),
      }, 'Dáme si to'),
      h('button', {
        'data-focus': 'accept-other', onclick: () => turnDown(shown, (meal) => refuse(meal, 'tonight', today)),
      }, 'Něco jiného')),
    more(answers.who === 'family' && h('button', {
      class: 'chip', 'data-focus': 'kids', onclick: () => turnDown(shown, notForKids),
    }, 'Děti to nejedí')));

  /** The answer that most likely leaves nothing to offer, and what to say instead. */
  const tooStrict = () => {
    if (answers.home === 'yes') return { change: { home: 'no' }, says: 'Nabídnout i s\u00a0nákupem' };
    if (answers.time) return { change: { time: '' }, says: 'Nabídnout i delší vaření' };
    return null;
  };
  const nothingTitle = () => {
    if (answers.home === 'yes') return refused.length ? 'Z\u00a0toho, co je doma, už nic dalšího není' : 'Z\u00a0toho, co je doma, nic nevyjde';
    return refused.length ? 'Další takové jídlo už v seznamu není' : 'Nic takového v seznamu není';
  };
  const nothingLeft = (strict = tooStrict()) => h('div', {},
    h('div', { class: 'plate' },
      h('h1', {}, nothingTitle()),
      h('p', { class: 'meta' }, answers.home === 'yes'
        ? 'Na ostatní by se muselo moc dokoupit.' : 'Klepnutím nahoře změníte odpověď.')),
    strict && h('button', { class: 'primary wide', onclick: () => { Object.assign(answers, strict.change); return step(); } }, strict.says),
    refused.length > 0 && h('button', { class: 'wide', onclick: () => { forget(); return step(); } }, 'Projít je znovu'),
    more());

  /** Offers a dinner at once, for those who usually eat that day. */
  const restart = async () => {
    isOffering = true;
    offerAgain = restart;
    forget();
    atHome = (await get('/pantry')).filter((food) => !food.likely_gone);
    // Somebody marked it because it does not wait.
    const home = atHome.some((food) => food.use_up) ? 'use_up' : 'no';
    Object.assign(answers, { who: day.who === 'nobody' ? eaters : day.who, time: String(usualTime ?? ''), home });
    await step();
  };

  /** What is planned for this week goes first, then the offers. */
  const choose = async () => {
    const swaps = await get('/today/swaps');
    if (!swaps.length) {
      await restart();
      return;
    }
    isOffering = true;
    offerAgain = choose;
    redraw(body, otherTimes(),
      swapChoice({
        swaps, planned: day.meal, pick: swap, leave: leave(),
        others: async () => {
          await restart();
          scrollTo(0, 0);
        },
      }),
      urgentLine());
  };
  const swap = async (other) => {
    const done = await swapTonight(day, other);
    await load();
    replaced = { line: replacedLine(done), revision: day.revision };
    await showPlanned();
    scrollTo(0, 0);
  };

  const chooseAnother = async () => {
    await choose();
    scrollTo(0, 0);
  };

  const showDay = async () => {
    if (day.meal) await showPlanned();
    else if (day.who === 'nobody') showNobody();
    else if (count === 0) redraw(body, firstSteps());
    else await choose();
  };

  /** The other phone may have changed the plan. Only another dish is read from the top. */
  const redrawDay = async () => {
    const shown = day.meal?.id;
    await load();
    await showDay();
    if (day.meal?.id !== shown) scrollTo(0, 0);
  };

  // Only a dinner that is shown as decided. Nobody is taken away from an offer.
  const isStill = (revision) => body.isConnected && !isOffering && day.revision === revision
    && !document.querySelector('dialog[open]') && !hasUnsavedInput();
  lookAgain = async () => {
    const { revision } = day;
    if (!isStill(revision)) return;
    try {
      await sendWaiting();
      const { day: now } = await get('/today');
      const isSame = now.revision === revision
        && (!now.meal || JSON.stringify(await get(recipeOf(now))) === JSON.stringify(recipe));
      if (isSame || !isStill(revision)) return;
      await redrawDay();
    } catch (error) {
      // Without a connection it stays as it is.
      if (!(error instanceof ApiError)) throw error;
    }
  };

  if (!day.meal) dropEvening();
  await showDay();

  return h('section', {}, dateLine(today), body);
}

const dateLine = (today) => h('p', { class: 'date' }, `${weekday(today)} ${dayMonth(today)}`);

/**
 * The same without a connection: the dinner as this phone last saw it and the dish that
 * is being cooked. Null when there is neither. `retry` tries to connect again.
 */
export function tonightOffline(retry) {
  const today = todayHere();
  const { who, recipe } = knownEvening(today) ?? {};
  const dish = startedDish();
  if (!recipe && !dish) return null;
  const isOther = dish && dish.meal !== recipe?.id;
  return h('section', {},
    dateLine(today),
    h('p', { class: 'reminder' }, recipe ? 'Bez spojení. Takhle vypadal dnešek naposledy.' : 'Bez spojení.'),
    isOther && [h('h2', {}, tied(dish.recipe.name)), goOnLink(dish)],
    recipe && [
      h('div', { class: 'plate' },
        h('h1', {}, tied(recipe.name)),
        h('p', { class: 'meta' }, dotted(forWhom(who), portions(recipe.portions), minutes(recipe.minutes))),
        recipe.missing?.length > 0 && h('p', { class: 'meta' }, `Chybí: ${fewNames(recipe.missing, 3)}`)),
      cookLink(recipe, who, today),
    ],
    h('div', { class: 'quiet' },
      h('button', { class: 'button', onclick: retry }, 'Zkusit znovu'),
      h('a', { class: 'button', href: '#/nakup' }, 'Otevřít nákup')),
    recipe && recipeBody(recipe));
}

/** Answers to the question about food at home. */
function homeOptions(foods) {
  const marked = foods.filter((food) => food.use_up).map((food) => food.name);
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
