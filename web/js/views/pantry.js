import { get, post, remove } from '../api.js';
import { h, icon } from '../dom.js';

export async function pantry() {
  const list = h('ul', { class: 'stock' });
  const empty = h('p', {}, 'Zapiš, co je v lednici a ve spíži. Podle toho se dá vybírat večeře a kratší bude i nákup.');

  const draw = (items) => {
    empty.hidden = items.length > 0;
    list.replaceChildren(...items.map((item) => h('li', {},
      h('span', {}, item.name),
      h('button', {
        class: 'icon-button', 'aria-label': `${item.name} došlo`,
        onclick: async () => {
          await remove(`/pantry/${item.id}`);
          draw(await get('/pantry'));
        },
      }, icon('close')))));
  };

  const input = h('input', { id: 'food', required: true, autocomplete: 'off', enterkeyhint: 'done', placeholder: 'rýže, vejce, smetana' });
  const submit = async (event) => {
    event.preventDefault();
    draw(await post('/pantry', { names: input.value }));
    input.value = '';
    input.focus();
  };

  draw(await get('/pantry'));
  return h('section', {},
    h('h1', {}, 'Co je doma'),
    h('form', { class: 'inline', onsubmit: submit },
      h('label', { for: 'food' }, 'Suroviny oddělené čárkou'), input,
      h('button', { class: 'primary' }, 'Přidat')),
    empty, list);
}
