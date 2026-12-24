// The field for things of one's own, always at hand over the shopping list.

import { h, notice } from '../dom.js';
import { completed, divided, isTooLong, offers } from '../lines.js';

/**
 * `add` gets the things somebody typed, `known` gives the page and the lines to
 * offer names from.
 */
export function addingForm({ add, known }) {
  const field = h('input', {
    type: 'text', name: 'thing', placeholder: 'Přidat, třeba mléko 2 l', 'aria-label': 'Přidat do nákupu',
    autocomplete: 'off', autocapitalize: 'none', enterkeyhint: 'done', maxlength: 400, 'data-focus': 'add',
  });
  const offered = h('ul', { class: 'offered chips', 'aria-label': 'Přidáno dřív', hidden: true });

  const offer = () => {
    const { page, lines } = known();
    // Without a letter it would only cover what is under it.
    const isAsked = page && field.value.trim() && document.activeElement === field;
    const names = isAsked ? offers(page, lines, field.value) : [];
    offered.replaceChildren(...names.map((name) => h('li', {},
      // It must not take the focus: the keyboard would go down.
      h('button', { type: 'button', class: 'chip', onmousedown: (event) => event.preventDefault(), onclick: () => pick(name) }, name))));
    offered.hidden = !names.length;
  };
  const save = (text) => {
    const things = divided(text);
    if (things.some(isTooLong)) {
      notice('Jedna věc může mít nejvýš 80 znaků. Víc věcí oddělte čárkou.');
      return;
    }
    if (things.length) add(things);
    field.value = '';
    field.focus();
    offer();
  };
  const pick = (name) => save(completed(field.value, name));

  field.addEventListener('input', offer);
  field.addEventListener('focus', offer);
  field.addEventListener('blur', () => { offered.hidden = true; });

  return h('form', { class: 'adding', onsubmit: () => save(field.value) },
    field,
    h('button', { class: 'primary', onmousedown: (event) => event.preventDefault() }, 'Přidat'),
    offered);
}
