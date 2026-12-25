// It got late for the planned dinner: something quick instead, in one step there and back.

import { get, post } from '../api.js';
import { h } from '../dom.js';
import { fewNames } from '../format.js';
import { whereTo, withOthers } from './move.js';
import { offerPlate } from './offer.js';

/**
 * Asks for something quick instead of the dinner of `day`; `instead` is what somebody
 * agreed with: `{ meal }` or 'nobody'. Says whether it `isDone`, or else what comes
 * `nearest`, an offer or null, when nothing is ready. Another hurry of the same evening
 * comes instead of the last one, and the planned dinner stays where it was put.
 */
export async function hurry({ date, revision }, instead = null) {
  const { done, nearest = null } = await post('/today/hurry', { date, revision, instead });
  return { isDone: Boolean(done), nearest };
}

/**
 * What became of the dinner that the one of `day` stands in for, `waiting` as the server
 * tells it, and how to take it back; see `changed`.
 */
export const standsIn = ({ date, revision }, waiting) => ({
  says: withOthers(whereTo(waiting.meal, waiting.moved_to, waiting.people), waiting.moved ?? []),
  undo: () => post('/today/hurry/back', { date, revision }),
  isTrue: async () => JSON.stringify((await get('/today')).waiting) === JSON.stringify(waiting),
});

/**
 * Nothing quick is ready: `nearest` lacks the least. `agree` gets its meal, `callOff` is for
 * nobody cooking, `others` goes on to the offers, `leave` is the button that ends it.
 */
export const nothingQuick = ({ nearest, agree, callOff, others, leave }) => h('div', { class: 'deal' },
  nearest && h('p', { class: 'meta' }, 'Nic rychlého, na co by bylo všechno doma, teď není. Na tohle chybí nejmíň: ',
    h('b', {}, fewNames(nearest.missing, 4)), '.'),
  // What is missing is said above, however much of it there is.
  nearest ? offerPlate({ ...nearest, ingredients: 0, missing: [] }) : h('div', { class: 'plate offer' },
    h('h1', {}, 'Nic rychlejšího teď není'),
    h('p', { class: 'meta' }, 'Ostatní jídla trvají déle, nebo by vzala, co je koupené na další dny.')),
  h('div', { class: 'actions' },
    nearest
      ? h('button', { class: 'primary', 'data-autofocus': true, onclick: () => agree(nearest.meal) }, 'Dáme si to')
      : h('button', { onclick: others }, 'Jiné jídlo'),
    h('button', { onclick: callOff }, 'Dnes nevaříme')),
  h('div', { class: 'more' }, leave));
