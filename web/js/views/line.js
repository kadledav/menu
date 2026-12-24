// All about one line of the shopping list, on a sheet: the dinners it is for, its
// department and what was added to it by hand.

import { h, notice, sheet } from '../dom.js';
import { tied } from '../format.js';

const wishForm = (wish, { change, close }) => {
  const field = h('input', {
    type: 'text', value: wish.text, required: true, maxlength: 80, autocomplete: 'off',
    autocapitalize: 'none', enterkeyhint: 'done', 'aria-label': 'Přidáno ručně',
  });
  const save = () => {
    const text = field.value.trim();
    if (text && text !== wish.text) change({ kind: 'edit', ids: wish.ids, text });
    close();
  };
  return h('form', { class: 'wish', onsubmit: save },
    field,
    h('button', { class: 'primary' }, 'Uložit'),
    h('button', {
      type: 'button', class: 'danger',
      onclick: () => {
        change({ kind: 'remove', ids: wish.ids });
        close();
      },
    }, 'Smazat'));
};

/** `change` makes a change of the list. */
export const openLine = (line, departments, change) => sheet(tied(line.name), (close) => {
  const place = ({ target }) => {
    change({ kind: 'place', key: line.key, name: line.own[0]?.text ?? line.name, own: line.own[0]?.ids[0], department: target.value });
    close();
    notice(`Příště to bude rovnou v oddělení ${departments.find(({ code }) => code === target.value).title}.`);
  };
  return h('div', { class: 'line-sheet' },
    line.quantity && h('p', { class: 'meta' }, `Koupit ${line.quantity}`),
    line.meals.length > 0 && [
      h('h3', {}, 'Na večeře'),
      h('ul', {}, line.meals.map((meal) => h('li', {}, tied(meal)))),
    ],
    line.own.length > 0 && [
      h('h3', {}, line.meals.length ? 'K tomu přidáno' : 'Přidáno ručně'),
      line.own.map((wish) => wishForm(wish, { change, close })),
    ],
    h('label', { class: 'field' }, 'Oddělení',
      h('select', { onchange: place }, departments.map(({ code, title }) =>
        h('option', { value: code, selected: code === line.department }, title)))));
});
