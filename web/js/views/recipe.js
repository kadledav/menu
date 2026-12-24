import { get, post, remove } from '../api.js';
import { dotted, h, notice } from '../dom.js';
import { forWhom, minutes, portions, tied } from '../format.js';
import { photo } from '../photo.js';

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
  return h('section', {},
    meal.photo && h('div', { class: 'plate served' }, photo(meal)),
    h('h1', {}, meal.tip && h('span', { class: 'badge' }, 'Nové jídlo'), tied(meal.name)),
    h('p', { class: 'meta' }, dotted(minutes(meal.minutes), who && forWhom(who), meal.kids_eat ? 'jí i děti' : 'jen pro dospělé')),
    recipeBody(meal),
    h('div', { class: 'actions' },
      meal.tip && h('button', { class: 'primary', onclick: adopt }, 'Přidat mezi naše'),
      h('a', { class: 'button', href: `#/jidla/${id}/upravit` }, 'Upravit'),
      h('button', { class: 'danger', onclick: drop }, 'Odebrat')));
}

/** Ingredients and steps of a recipe. */
export function recipeBody(meal) {
  if (!meal.scaled.length && !meal.steps) {
    return h('p', {}, 'Recept zatím chybí. ', h('a', { href: `#/jidla/${meal.id}/upravit` }, 'Doplnit recept'));
  }
  return h('div', { class: 'recipe' },
    meal.scaled.length > 0 && [
      h('h2', {}, `Suroviny na ${portions(meal.portions)}`),
      h('ul', { class: 'ingredients' }, meal.scaled.map((line) =>
        h('li', {},
          h('span', { class: 'quantity' }, line.quantity ?? ''),
          h('span', {}, line.name, line.note && h('small', {}, ` ${line.note}`)),
          line.at_home && h('span', { class: 'at-home' }, 'doma')))),
    ],
    meal.steps && [
      h('h2', {}, 'Postup'),
      h('ol', { class: 'steps' }, meal.steps.split(/\n+/).filter((step) => step.trim())
        .map((step) => h('li', {}, step.trim().replace(/^\d+[.)]\s*/, '')))),
    ]);
}
