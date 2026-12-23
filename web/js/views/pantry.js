import { get, post, remove } from '../api.js';
import { h, icon, redraw } from '../dom.js';

export async function pantry() {
  const list = h('ul', { class: 'stock' });
  const empty = h('p', {}, 'Zapiš, co je v lednici a ve spíži. Podle toho se dá vybírat večeře a kratší bude i nákup.');

  const draw = (items) => {
    empty.hidden = items.length > 0;
    redraw(list, items.map((item) => h('li', {},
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
  // Saved one after another, while the next food is being typed.
  let earlier = Promise.resolve();
  const add = async () => {
    const names = input.value;
    input.value = '';
    input.focus();
    const saving = earlier.then(() => post('/pantry', { names }));
    earlier = saving.catch(() => {});
    try {
      draw(await saving);
    } catch (error) {
      input.value = [names, input.value].filter(Boolean).join(', ');
      throw error;
    }
  };
  // Does not wait for `add`: the form would ignore the next food meanwhile.
  const submit = () => { add(); };

  draw(await get('/pantry'));
  return h('section', {},
    h('h1', {}, 'Co je doma'),
    h('form', { class: 'inline', onsubmit: submit },
      h('label', { for: 'food' }, 'Suroviny oddělené čárkou'), input,
      h('button', { class: 'primary' }, 'Přidat')),
    empty, list);
}
