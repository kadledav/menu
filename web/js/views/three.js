// Three dinners at once: a tap on a photo decides, and a child can point at one.

import { post } from '../api.js';
import { dotted, h } from '../dom.js';
import { foodFor, foodTaken, minutes, tied } from '../format.js';
import { photo, thumb } from '../photo.js';

/** `pick` gets the meal somebody tapped. */
export const threePlates = (offers, pick) => h('div', { class: 'plate offer trio', role: 'group', 'aria-label': 'Co dnes k\u00a0večeři?' },
  offers.map((offer, index) => plate(offer, index === 0, () => pick(offer.meal))));

function plate({ meal, ...food }, isFirst, onclick) {
  const picture = photo(meal) || thumb(meal);
  // The name is right next to it.
  if (meal.photo) picture.alt = '';
  return h('button', { onclick, 'data-focus': isFirst && 'accept', 'data-autofocus': isFirst },
    picture,
    h('span', { class: 'two-rows' },
      meal.tip && h('span', { class: 'badge' }, 'Nové jídlo'),
      h('b', {}, tied(meal.name)),
      h('small', {}, dotted(minutes(meal.minutes) ?? 'doba neuvedena', foodFor(food, 2), foodTaken(food.takes, 1)))));
}

export const idsOf = (offers) => offers.map(({ meal }) => meal.id);

/** Those of the `meals` that can still be had tonight, with what is true of them now. */
export const shownAgain = async (meals, who) => (await post('/today/three/shown', { meals, who })).offers;

/** An answer that can be taken back, as `refuse` of one offer. */
export async function refuseThree(offers) {
  const { date } = await post('/today/three/none', { meals: idsOf(offers) });
  return { kind: 'three', offers, date };
}

/** Returns the offers to be shown again. */
export async function takeBackThree({ offers, date }) {
  await post('/today/three/back', { meals: idsOf(offers), date });
  return offers;
}
