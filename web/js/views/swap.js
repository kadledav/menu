// Something else tonight: the dinners of this week come first, their food may be bought.

import { dotted, h } from '../dom.js';
import { fewNames, minutes, tied, weekday } from '../format.js';

/**
 * `swaps` are days with a dinner that could be had tonight, `planned` is the one there is.
 * `pick` gets the day, `others` goes on to other offers, `leave` is the button that ends it.
 */
export const swapChoice = ({ swaps, planned, pick, others, leave }) => h('div', { class: 'swaps' },
  h('h1', {}, planned ? 'Co místo toho?' : 'Co dnes k\u00a0večeři?'),
  h('p', { class: 'meta' }, planned
    ? ['Dnes je v\u00a0plánu ', h('b', {}, tied(planned.name)), '. Prohodit s:']
    : 'Něco z\u00a0plánu na tenhle týden? Ten den pak zůstane volný.'),
  h('div', { class: 'answers' },
    swaps.map(({ day, missing }, index) => h('button', { 'data-autofocus': index === 0, onclick: () => pick(day) },
      h('span', { class: 'two-rows' },
        h('small', {}, weekday(day.date)),
        h('b', {}, tied(day.meal.name)),
        dotted(minutes(day.meal.minutes), missing.length ? `chybí: ${fewNames(missing, 2)}` : 'nic nechybí')))),
    h('button', { class: 'plain', onclick: others }, 'Nabídnout jiné jídlo')),
  h('div', { class: 'more' }, leave));
