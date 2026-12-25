import { get, post, put, remove } from '../api.js';
import { choices, dotted, h, notice } from '../dom.js';
import { forWhom, minutes, onPortions, tied } from '../format.js';
import { photo } from '../photo.js';
import { stepsOf } from '../steps.js';
import { cookLink } from './cooking.js';
import { ingredients } from './ingredients.js';
import { unsureOf } from './meatless.js';
import { openPlacing } from './move.js';
import { undoBar } from './undo.js';

/** Of a planned dinner when `who` and `date` are given. */
export async function recipe({ today }, id, who, date) {
  const meal = await get(`/meals/${id}${who ? `?who=${who}&date=${date ?? today}` : ''}`);
  const drop = async () => {
    if (!confirm(`Odebrat „${meal.name}“ ze seznamu? Zmizí i z naplánovaných dnů.`)) return;
    await remove(`/meals/${id}`);
    notice('Jídlo je odebrané.');
    location.hash = meal.tip ? '#/jidla/tipy' : '#/jidla';
  };
  const adopt = async () => {
    await post(`/meals/${id}/ours`);
    notice('Přidáno mezi vaše jídla.');
    location.hash = '#/jidla/tipy';
  };
  const undo = undoBar((putBack) => putBack());
  undo.element.classList.add('long');
  const plan = async () => {
    const done = await openPlacing(meal, today);
    if (done) undo.show(done.says, done.undo);
  };
  return h('section', {},
    h('div', { class: meal.photo ? 'plate served' : 'plate' },
      photo(meal),
      h('h1', {}, meal.tip && h('span', { class: 'badge' }, 'Nové jídlo'), tied(meal.name)),
      h('p', { class: 'meta' }, dotted(minutes(meal.minutes), who && forWhom(who), meal.kids_eat ? 'jí i děti' : 'jen pro dospělé', meal.has_meat === 'no' && 'bez masa')),
      unsureOf(meal) && h('p', { class: 'meta' }, unsureOf(meal))),
    cookLink(meal, who, date),
    h('div', { class: 'quiet' }, h('button', { class: 'button', onclick: plan }, 'Naplánovat')),
    recipeBody(meal),
    !meal.tip && tasteField(meal),
    h('div', { class: 'actions' },
      meal.tip && h('button', { class: 'primary', onclick: adopt }, 'Přidat mezi naše'),
      h('a', { class: 'button', href: `#/jidla/${id}/upravit` }, 'Upravit'),
      h('button', { class: 'danger', onclick: drop }, 'Odebrat')),
    undo.element);
}

/** How often they want it, as they say it after a dinner or here. */
function tasteField(meal) {
  const never = h('p', { class: 'meta' }, 'Nenabízí se, mezi recepty zůstává.');
  never.hidden = meal.taste !== 'never';
  return h('div', { class: 'taste' },
    choices({
      name: 'taste', legend: 'Jak často?', value: meal.taste,
      options: [['often', 'Častěji'], ['sometimes', 'Občas'], ['never', 'Už ne']],
      onpick: async (taste) => {
        await put(`/meals/${meal.id}/taste`, { taste });
        never.hidden = taste !== 'never';
      },
    }),
    never);
}

/** Ingredients and steps of a recipe. */
export function recipeBody(meal) {
  if (!meal.scaled.length && !meal.steps) {
    return h('p', {}, 'Recept zatím chybí. ', h('a', { href: `#/jidla/${meal.id}/upravit` }, 'Doplnit recept'));
  }
  return h('div', { class: 'recipe' },
    meal.scaled.length > 0 && [
      h('h2', {}, `Suroviny ${onPortions(meal.portions)}`),
      ingredients(meal),
    ],
    meal.steps && [
      h('h2', {}, 'Postup'),
      h('ol', { class: 'steps' }, stepsOf(meal.steps).map((step) => h('li', {}, tied(step)))),
    ]);
}
