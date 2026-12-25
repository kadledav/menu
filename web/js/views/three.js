// Three dinners at once: a tap on a photo decides, and a child can point at one. Both
// phones offer the same ones; the server says which.

import { ApiError, Conflict, get, post, put } from '../api.js';
import { dropSent, keepSent, untoldSent } from '../asked.js';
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

/** What the offers went by, as the answers of the screen Dnes. */
const answersOf = ({ who, max_minutes: time, prefer_at_home: isHome, use_up: usesUp, new_dishes: isNew }) => ({
  who, time: String(time ?? ''), home: usesUp ? 'use_up' : isNew ? 'new' : isHome ? 'yes' : 'no',
});
const shownAs = ({ number, is_sent: isSent, offers, ...by }) => ({ number, isSent, offers, answers: answersOf(by) });

/** What either phone offers for tonight, as it is now, or null. */
export async function sharedThree() {
  const three = await get('/today/three');
  return three && shownAs(three);
}

/**
 * Other dinners for both phones by this `wish`, in place of those with the number
 * `insteadOf`; with `meals` just these. When the other phone was faster, `isOthers` and the
 * three are what it brought. They are null when nothing fits.
 */
export async function openThree(wish, insteadOf, { meals = null, isSent = false } = {}) {
  const { three, is_others: isOthers } = await put('/today/three', { ...wish, instead_of: insteadOf, meals, is_sent: isSent });
  return { three: three && shownAs(three), isOthers };
}

/** Nobody is asked about them any more. */
export const closeThree = (number) => post('/today/three/close', { number });

/** Somebody else is asked about these. Without a connection the server hears of it later. */
export async function tellSent(date, number) {
  keepSent(date, number);
  try {
    await post('/today/three/sent', { number });
  } catch (error) {
    if (error instanceof Conflict) dropSent();
    if (error instanceof Conflict || !(error instanceof ApiError)) throw error;
    return;
  }
  dropSent();
}

/** Tells the server what it did not hear of. Other ones may be offered by now. */
export async function tellSentAgain(date) {
  const number = untoldSent(date);
  if (number === null) return;
  await tellSent(date, number).catch((error) => {
    if (!(error instanceof Conflict)) throw error;
  });
}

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
