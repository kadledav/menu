// For how many it is cooked one evening: guests, or only one of the two.

import { h } from '../dom.js';
import { portions } from '../format.js';

const MOST = 50;

/**
 * Buttons around a number. `usual` is how many portions the household makes; it is
 * one of the numbers also when it is not a whole one. `chosen` gives null for it.
 */
export function portionsField(usual, chosen) {
  let now = chosen ?? usual;
  let common = usual;
  const shown = h('output', {});
  const step = (label, sign, next) => h('button', {
    type: 'button', class: 'icon-button', 'aria-label': label, onclick: () => set(next()),
  }, sign);
  const passes = (value, from) => (Math.min(value, from) < common && common < Math.max(value, from) ? common : value);
  const less = step('Méně porcí', '−', () => Math.max(1, passes(Math.ceil(now) - 1, now)));
  const more = step('Víc porcí', '+', () => Math.min(MOST, passes(Math.floor(now) + 1, now)));
  const set = (value) => {
    now = value;
    shown.textContent = portions(now);
    less.disabled = now <= 1;
    more.disabled = now >= MOST;
  };
  set(now);
  return {
    element: h('div', { class: 'stepper', role: 'group', 'aria-label': 'Kolik vařit' }, h('b', {}, 'Vařit'), less, shown, more),
    chosen: () => (now === common ? null : now),
    /** Other people eat: as many portions as they usually do. */
    reset: (value) => {
      common = value;
      set(value);
    },
  };
}
