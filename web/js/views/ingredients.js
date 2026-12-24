import { h } from '../dom.js';
import { tied } from '../format.js';

/** The ingredients of a recipe with the amounts for those who eat. */
export const ingredients = ({ scaled }) => h('ul', { class: 'ingredients' }, scaled.map((line) =>
  h('li', {},
    h('span', { class: 'quantity' }, line.quantity ?? ''),
    h('span', {}, tied(line.name), line.note && h('small', {}, ` ${tied(line.note)}`)),
    line.at_home && h('span', { class: 'at-home' }, 'doma'))));
