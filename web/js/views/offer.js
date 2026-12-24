// One offered meal, on tonight's screen and while planning a week.

import { Conflict, get, put, remove } from '../api.js';
import { dotted, h, sheet } from '../dom.js';
import { fewNames, foodFor, foodTaken, lastEaten, minutes, tied } from '../format.js';
import { photo } from '../photo.js';
import { recipeBody } from './recipe.js';

/** The plate with the meal and the reasons for it; one from the list has none. */
export function offerPlate({ meal, days_since: days, never_eaten: isNew, uses_up: usesUp = [], for_weekend: long, ...food }) {
  const says = foodFor(food);
  const taken = foodTaken(food.takes);
  return h('div', { class: meal.photo ? 'plate offer served' : 'plate offer', 'aria-live': 'polite' },
    photo(meal),
    h('h1', {}, meal.tip && h('span', { class: 'badge' }, 'Nové jídlo'), tied(meal.name)),
    h('p', { class: 'meta' }, dotted(
      minutes(meal.minutes) ?? 'doba neuvedena', !meal.tip && (days ? lastEaten(days) : isNew && 'v plánu ještě nebylo'))),
    usesUp.length > 0 && h('p', { class: 'meta' }, `Spotřebuje se: ${fewNames(usesUp)}`),
    says && h('p', { class: 'meta' }, says),
    taken && h('p', { class: 'meta' }, taken),
    long && h('p', { class: 'meta' }, 'Hodí se spíš na víkend'),
    // Nobody knows a new dish by its name.
    meal.tip && h('button', { class: 'plain', onclick: () => showRecipe(meal) }, 'Ukázat recept'));
}

async function showRecipe({ id, name }) {
  const recipe = await get(`/meals/${id}`);
  await sheet(name, () => recipeBody(recipe));
}

// An answer to an offer that can be taken back. Each remembers the offer, and
// what the server needs to know to forget it.

/** `dinner` is the day it was offered for. A long meal may be refused only for working days. */
export async function refuse(offer, during, dinner) {
  const { date, only_workdays: isOnWorkdays } = await put(`/refusals/${offer.meal.id}`, { during, dinner });
  return { kind: 'refused', offer, date, isOnWorkdays };
}

export async function notForKids(offer) {
  return { kind: 'kids', offer: await setKidsEat(offer, false) };
}

/** Returns the offer to be shown again. */
export async function takeBack({ kind, offer, date }) {
  if (kind === 'kids') {
    try {
      return await setKidsEat(offer, true);
    } catch (error) {
      if (!(error instanceof Conflict)) throw error;
      // Somebody changed the recipe meanwhile. This says nothing about the rest of it.
      const { revision } = await get(`/meals/${offer.meal.id}`);
      return setKidsEat({ ...offer, meal: { ...offer.meal, revision } }, true);
    }
  }
  await remove(`/refusals/${offer.meal.id}?date=${date}`);
  return offer;
}

async function setKidsEat(offer, eat) {
  const { id, revision } = offer.meal;
  const changed = await put(`/meals/${id}/kids`, { kids_eat: eat, revision });
  return { ...offer, meal: { ...offer.meal, revision: changed.revision } };
}

/** The button that takes back the last answer. */
export const undoButton = (last, onclick) => h('button', {
  class: 'chip', 'data-focus': 'undo', onclick, 'aria-label': last.offers ? 'Vrátit předchozí tři jídla' : `Vrátit ${last.offer.meal.name}`,
}, 'Vrátit');

/** A choice from the family's own meals; `extra` options go first. */
export async function mealSelect(selected, ...extra) {
  const all = await get('/meals?brief=true');
  const element = h('select', { id: 'pick' },
    extra,
    all.map((meal) => h('option', { value: meal.id, selected: meal.id === selected }, meal.name)));
  return { element, chosen: () => all.find((meal) => String(meal.id) === element.value) };
}
