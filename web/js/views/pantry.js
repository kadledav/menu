import { Conflict, get, post, put, remove } from '../api.js';
import { h, icon, keptRows, notice } from '../dom.js';
import { dayMonth, shortDay } from '../format.js';
import { keepFresh } from '../refresh.js';

export async function pantry() {
  const list = h('ul', { class: 'stock' });
  const goneList = h('ul', { class: 'stock' });
  const empty = h('p', {}, 'Zapiš, co je v lednici a ve spíži. Podle toho se dá vybírat večeře a kratší bude i nákup.');
  const hint = h('p', { class: 'meta' }, 'Klepnutím označíš, co je potřeba spotřebovat.');
  const gone = h('div', {},
    h('h2', {}, 'Asi už došlo'),
    h('p', { class: 'meta' }, 'Bylo koupené na večeři, která už byla.'),
    goneList);

  /** Runs a change of one food. What is being typed survives a conflict. */
  const alter = (work) => keep(async () => {
    try {
      await work();
    } catch (error) {
      if (!(error instanceof Conflict)) throw error;
      draw(await get('/pantry'));
      notice(error.message);
    }
  });
  const set = (item, change) => alter(async () => draw(
    await put(`/pantry/${item.id}`, { revision: item.revision, ...change })));
  const removal = (item) => h('button', {
    class: 'icon-button', 'data-focus': `remove-${item.id}`, 'aria-label': `${item.name} došlo`,
    onclick: () => alter(async () => {
      await remove(`/pantry/${item.id}?revision=${item.revision}`);
      draw(await get('/pantry'));
    }),
  }, icon('close'));

  const drawStock = keptRows((item) => item.id, (item) => h('li', {},
    h('button', {
      class: 'food', 'data-focus': `food-${item.id}`, 'aria-pressed': String(item.use_up),
      onclick: () => set(item, { use_up: !item.use_up }),
    }, h('span', {}, item.name),
    item.use_up && h('small', { class: 'use-up' }, 'spotřebovat'),
    item.until && h('small', {}, `do ${shortDay(item.until)} ${dayMonth(item.until)}`)),
    removal(item)));
  const drawGone = keptRows((item) => item.id, (item) => h('li', {},
    h('span', { class: 'food' }, item.name),
    h('button', {
      class: 'chip', 'data-focus': `keep-${item.id}`, 'aria-label': `${item.name}: ještě je`,
      onclick: () => set(item, { still_there: true }),
    }, 'Ještě je'),
    removal(item)));

  const draw = (items) => {
    const here = items.filter((item) => !item.likely_gone);
    const past = items.filter((item) => item.likely_gone);
    empty.hidden = items.length > 0;
    hint.hidden = !here.length;
    gone.hidden = !past.length;
    drawStock(list, here);
    drawGone(goneList, past);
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
  const submit = () => { keep(add); };

  const content = h('section', {},
    h('h1', {}, 'Co je doma'),
    h('form', { class: 'inline', onsubmit: submit },
      h('label', { for: 'food' }, 'Suroviny oddělené čárkou'), input,
      h('button', { class: 'primary' }, 'Přidat')),
    empty, hint, list, gone);
  const keep = keepFresh(content, () => get('/pantry'), draw);
  draw(await get('/pantry'));
  return content;
}
