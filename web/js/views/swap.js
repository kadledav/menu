// Something else tonight: quicker when it got late, or a dinner of this week, whose food may
// be bought.

import { dotted, h } from '../dom.js';
import { fewNames, foodTaken, minutes, tied, weekday } from '../format.js';

const row = (small, title, says) => h('span', { class: 'two-rows' }, small && h('small', {}, small), h('b', {}, title), says);

/**
 * `swaps` are days with a dinner that could be had tonight, `planned` is the one there is.
 * `yesterday` opens the dinner of that day with the name `was`, when it could be had.
 * `pick` gets the day, `hurry` is for a planned one that there is no time to cook, `others` goes on
 * to other offers, `leave` is the button that ends it.
 */
export const swapChoice = ({ swaps, planned, pick, was, yesterday, hurry, others, leave }) => h('div', { class: 'swaps' },
  h('h1', {}, planned ? 'Co místo toho?' : 'Co dnes k\u00a0večeři?'),
  h('p', { class: 'meta' }, planned
    ? ['Dnes je v\u00a0plánu ', h('b', {}, tied(planned.name)), '.']
    : 'Něco z\u00a0plánu na tenhle týden? Ten den pak zůstane volný.'),
  h('div', { class: 'answers' },
    hurry && h('button', { 'data-autofocus': true, onclick: hurry },
      row(null, 'Nestíháme', h('span', { class: 'dotted' }, 'Něco rychlého z\u00a0toho, co je doma'))),
    swaps.map(({ day, missing, takes = [] }, index) => h('button', { 'data-autofocus': !hurry && index === 0, onclick: () => pick(day) },
      row(planned ? `Prohodit: ${weekday(day.date)}` : weekday(day.date), tied(day.meal.name),
        dotted(minutes(day.meal.minutes), missing.length ? `Chybí: ${fewNames(missing, 2)}` : !takes.length && 'nic nechybí', foodTaken(takes))))),
    was && h('button', { onclick: yesterday }, row('Včera', tied(was), h('span', { class: 'dotted' }, 'Zbylo, nebo se nevařilo'))),
    h('button', { class: 'plain', onclick: others }, 'Nabídnout jiná jídla')),
  h('div', { class: 'more' }, leave));
