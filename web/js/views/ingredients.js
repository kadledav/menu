import { h } from '../dom.js';
import { tied } from '../format.js';

/** Of a recipe with the amounts for those who eat. While cooking nobody asks what is at home. */
export const ingredients = ({ scaled }, { isCooking = false } = {}) => h('ul', { class: 'ingredients' }, scaled.map((line) =>
  (line.is_title
    ? h('li', { class: 'title' }, tied(line.name))
    : h('li', {},
      h('span', { class: 'quantity' }, line.quantity ?? ''),
      h('span', {}, tied(line.name), line.note && h('small', {}, ` ${tied(line.note)}`)),
      !isCooking && line.at_home && h('span', { class: 'at-home' }, 'doma')))));
