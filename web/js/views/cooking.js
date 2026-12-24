// Cooking: one step at a time, to be read from a metre and turned with a knuckle.

import { Unreachable, get } from '../api.js';
import { amountsOf } from '../amounts.js';
import { stayAwake } from '../awake.js';
import { allowBell, canRing } from '../bell.js';
import { dropDish, isTimed, keepDish, left, newDish, openDish, running, timedDishes, timesOf, withTimer, withoutTimer } from '../cooking.js';
import { everyTap, h, icon, redraw, sheet, ticking } from '../dom.js';
import { knownRecipe } from '../evening.js';
import { fewNames, minutes, onPortions, outOf, tied } from '../format.js';
import { stepsOf } from '../steps.js';
import { minutesIn } from '../times.js';
import { ingredients } from './ingredients.js';

/** A wet finger touches twice. */
const BOUNCE_MS = 250;
/** A button that comes up under a finger is not pressed by its next tap. */
const NEW_MS = 500;
/** Up to how many letters a step is written in the largest letters, and in large ones. */
const SHORT = 90;
const MIDDLE = 190;

const clock = (time) => new Date(time).toLocaleTimeString('cs-CZ', { hour: 'numeric', minute: '2-digit' });

/** The way into cooking; none for a recipe without steps. */
export function cookLink(recipe, who, date) {
  if (!stepsOf(recipe.steps).length) return null;
  const dish = openDish(recipe.id);
  return h('a', { class: 'button primary cook', href: addressOf(recipe.id, who, date) },
    dish?.step || dish?.timers.length ? goOn(dish) : 'Vařit');
}

/** The way back to a dish that is under way. */
export const goOnLink = (dish) => h('a', { class: 'button primary cook', href: dish.address }, goOn(dish));

/** With the time that runs, or else with the step: both would not fit on a line. */
const goOn = (dish) => (isTimed(dish)
  ? h('span', {}, 'Pokračovat ve vaření', countdown(dish))
  : `Pokračovat ve vaření, krok ${dish.step + 1}`);

/** Ways to other dishes than `shown` whose times run, so that none is out of sight. */
export const otherTimes = (shown) => timedDishes().filter(({ meal }) => meal !== shown)
  .map((dish) => h('a', { class: 'button other-time', href: dish.address },
    h('span', {}, tied(dish.recipe.name), countdown(dish))));

/** " · 12:05", counted down as long as it is on the page. */
function countdown(dish) {
  const shown = h('span', { class: 'countdown' });
  ticking(shown, () => {
    const { rest, isOver } = timesOf(dish);
    const text = [isOver && 'čas vypršel', rest].filter(Boolean).map((part) => ` ·\u00a0${part}`).join('');
    if (shown.textContent !== text) shown.textContent = text;
  });
  return shown;
}

const amountsLine = (amounts) => h('ul', { class: 'amounts', 'aria-label': 'Kolik čeho' }, amounts.map(({ name, amount }) =>
  h('li', {}, `${tied(name)} `, h('b', {}, tied(amount)))));

const addressOf = (id, who, date) => `#/varit/${id}${who && date ? `/${who}/${date}` : ''}`;

/** Does not wait for the server when the recipe is in the phone already. */
export async function cooking(_, id, who, date) {
  const load = () => get(`/meals/${id}${who ? `?who=${who}&date=${date}` : ''}`);
  /** The dinner of today can be started without a connection too. */
  const first = async () => {
    try {
      return await load();
    } catch (error) {
      const recipe = error instanceof Unreachable && knownRecipe(id, who, date);
      if (recipe) return recipe;
      throw error;
    }
  };
  const address = addressOf(id, who, date);
  const known = openDish(id);
  let dish = known ? { ...known, address, away: false } : newDish(await first(), address);
  let steps = stepsOf(dish.recipe.steps);
  let isKept = false;
  const keep = (next) => {
    dish = next;
    // It was cooked or somebody logged out, and this screen is only about to go away.
    if (isKept && !openDish(id)) return;
    keepDish(dish);
    isKept = true;
  };
  const leaveTo = date ? '#/' : `#/jidla/${id}`;

  const progress = h('p', { class: 'progress', 'aria-hidden': 'true' });
  const step = h('div', { class: 'step', tabindex: -1, 'aria-live': 'polite' });
  const times = h('div', { class: 'times' });
  const back = h('button', { class: 'turn', onclick: everyTap(() => turn(-1)) }, 'Zpět');
  const next = h('button', { class: 'turn primary', onclick: everyTap(() => turn(1)) });

  let turned = 0;
  const turn = (by) => {
    const now = performance.now();
    if (now - turned < BOUNCE_MS) return;
    turned = now;
    const to = dish.step + by;
    if (to >= steps.length) {
      finish();
      return;
    }
    if (to < 0) return;
    keep({ ...dish, step: to });
    draw();
  };

  /** It is cooked. A time that still runs would be lost, so that is asked about first. */
  const finish = async () => {
    const still = running(dish);
    if (still.length && !await isOver(still)) return;
    dropDish(dish.meal);
    // Going back from there must not start it again.
    location.replace(leaveTo);
  };
  const isOver = async (still) => {
    let isSure = false;
    const since = performance.now();
    await sheet(still.length > 1 ? 'Odpočty ještě běží' : 'Odpočet ještě běží', (close) => h('div', { class: 'move-sheet' },
      h('ul', {}, still.map((timer) => h('li', {}, `Krok ${timer.step + 1}, konec v\u00a0${clock(timer.end)}`))),
      h('button', { type: 'button', class: 'primary', onclick: close }, 'Počkat'),
      h('button', {
        type: 'button',
        onclick: () => {
          if (performance.now() - since < NEW_MS) return;
          isSure = true;
          close();
        },
      }, 'Ukončit vaření')));
    return isSure;
  };

  const draw = () => {
    const text = steps[dish.step] ?? '';
    const amounts = amountsOf(steps, dish.recipe)[dish.step] ?? [];
    const at = outOf(dish.step + 1, steps.length);
    progress.textContent = at;
    step.className = `step ${text.length <= SHORT ? 'short' : text.length <= MIDDLE ? 'middle' : ''}`;
    step.replaceChildren(
      h('p', { class: 'visually-hidden' }, `Krok ${at}`),
      h('p', {}, tied(text)),
      ...(amounts.length ? [amountsLine(amounts)] : []));
    step.scrollTop = 0;
    back.disabled = dish.step === 0;
    next.textContent = dish.step + 1 < steps.length ? 'Další' : 'Hotovo';
    drawTimes();
  };

  // What each running time shows, to be counted down without drawing it again.
  let shownTimes = [];
  const sound = h('p', { class: 'meta' }, canRing
    ? 'Pípne, dokud je aplikace otevřená a\u00a0displej svítí. Ztišený telefon mlčí.'
    : 'Nepípne, konec se jen ukáže v\u00a0aplikaci.');
  const drawTimes = () => {
    const isCounted = (value) => dish.timers.some((timer) => timer.step === dish.step && timer.minutes === value);
    const offered = minutesIn(steps[dish.step] ?? '').filter((value) => !isCounted(value));
    shownTimes = dish.timers.map((timer) => ({ timer, shown: h('b', {}) }));
    redraw(times,
      shownTimes.map(({ timer, shown }) => h('div', { class: 'timer' },
        h('span', {}, shown, h('small', {}, ` krok ${timer.step + 1}, konec v\u00a0${clock(timer.end)}`)),
        h('button', {
          class: 'icon-button', 'aria-label': `Zrušit odpočet ${minutes(timer.minutes)}`,
          onclick: () => { keep({ ...withoutTimer(dish, timer) }); drawTimes(); },
        }, icon('close')))),
      shownTimes.length > 0 && sound,
      offered.length > 0 && h('div', { class: 'offered-times' }, offered.map((value) => h('button', {
        class: 'chip', onclick: () => { allowBell(); keep(withTimer(dish, value)); drawTimes(); },
      }, `Odpočítat ${minutes(value)}`))));
    count();
  };
  const count = () => {
    const now = Date.now();
    sound.hidden = !running(dish, now).length;
    for (const { timer, shown } of shownTimes) {
      const rest = left(timer.end, now);
      const text = rest ?? 'Čas vypršel';
      if (shown.textContent !== text) shown.textContent = text;
      shown.closest('.timer').classList.toggle('over', !rest);
    }
  };

  const showIngredients = () => {
    const { recipe } = dish;
    return sheet(`Suroviny ${onPortions(recipe.portions)}`, () => h('div', { class: 'recipe' },
      recipe.missing?.length > 0 && h('p', {}, h('b', {}, 'Chybí: '), fewNames(recipe.missing, 5)),
      ingredients(recipe, { isCooking: true })));
  };

  const leave = () => {
    // Whoever closes it does not want to be led back here by the app.
    keep({ ...dish, away: true });
    location.hash = leaveTo;
  };

  const content = h('section', { class: 'cooking' },
    h('header', {},
      h('button', { class: 'icon-button', 'aria-label': 'Zavřít vaření', onclick: leave }, icon('close')),
      h('div', {}, h('h1', {}, tied(dish.recipe.name)), progress),
      dish.recipe.scaled.length > 0 && h('button', { class: 'chip', onclick: showIngredients }, 'Suroviny')),
    step, times,
    h('div', { class: 'turns' }, back, next));

  if (steps.length) keep({ ...dish, step: Math.min(dish.step, steps.length - 1) });
  else {
    // Somebody removed the steps meanwhile, or the address was typed.
    dropDish(dish.meal);
    return h('section', {},
      h('h1', {}, tied(dish.recipe.name)),
      h('p', {}, 'Tenhle recept zatím nemá postup.'),
      h('div', { class: 'actions' }, h('a', { class: 'button primary', href: `#/jidla/${id}` }, 'Otevřít recept')));
  }
  draw();

  const isGone = ticking(content, count, stayAwake());

  if (known) refresh();
  return content;

  /** The recipe may have been changed since it was opened. Without a connection it stays. */
  async function refresh() {
    const recipe = await load().catch(() => null);
    if (!recipe || isGone()) return;
    const fresh = stepsOf(recipe.steps);
    if (!fresh.length) return;
    const look = (some, of) => JSON.stringify([some, amountsOf(some, of)]);
    const isSame = look(fresh, recipe) === look(steps, dish.recipe);
    steps = fresh;
    keep({ ...dish, recipe, step: Math.min(dish.step, steps.length - 1) });
    if (!isSame) draw();
  }
}
