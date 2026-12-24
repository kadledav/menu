import { Conflict, get, post, put, remove } from '../api.js';
import { everyTap, folded, h, icon, keptRows, notice } from '../dom.js';
import { calmOf } from '../calm.js';
import { boughtFor, listed, saidFor } from '../format.js';
import { keepFresh, sliding } from '../refresh.js';
import { inOrderOf, markedFirst } from '../stock.js';
import { askStaples } from './staples.js';

/** What was marked stays in its place until the finger is gone for this long. */
const HELD_MS = 1500;

export async function pantry() {
  const list = h('ul', { class: 'stock' });
  const goneList = h('ul', { class: 'stock' });
  const empty = h('p', {}, 'Zapište, co je v lednici a ve spíži. Podle toho se vybírají večeře a kratší bude i nákup.');
  const hint = h('p', { class: 'meta' }, 'Klepnutím označíte, co je potřeba spotřebovat.');
  const goneFoods = h('div', {},
    h('p', { class: 'meta' },
      '„Ještě je“ platí na pár dalších večeří, u\u00a0zbytku z\u00a0nákupu na jednu. „Máme vždycky“, dokud to neodeberete.'),
    goneList);
  const goneTitle = folded('gone', goneFoods);
  const gone = h('div', {}, goneTitle.element, goneFoods);
  const alwaysList = h('ul', { class: 'stock' });
  const alwaysTitle = folded('always', alwaysList);
  const always = h('div', {}, alwaysTitle.element, alwaysList);

  // What the page shows, in its order.
  let shown = [];
  // Changes are saved one after another, so the last tap is the one that stays.
  let earlier = Promise.resolve();
  const inTurn = (work) => keep(() => {
    const change = earlier.then(work);
    earlier = change.catch(() => {});
    return change;
  });

  /**
   * Runs a change of one food as it is after the changes before this one.
   * What is being typed survives a conflict.
   */
  const alter = ({ id }, work) => inTurn(async () => {
    const item = shown.find((food) => food.id === id);
    if (!item) return;
    try {
      await work(item);
    } catch (error) {
      if (!(error instanceof Conflict)) throw error;
      draw(await get('/pantry'));
      notice(error.message);
    }
  });
  const set = (food, change) => alter(food, async (item) => draw(
    await put(`/pantry/${item.id}`, { revision: item.revision, ...change(item) })));
  const removal = (food) => h('button', {
    class: 'icon-button', 'data-focus': `remove-${food.id}`, 'aria-label': `${food.name} došlo`,
    onclick: () => alter(food, async (item) => {
      await remove(`/pantry/${item.id}?revision=${item.revision}`);
      draw(await get('/pantry'));
    }),
  }, icon('close'));

  const row = (item) => h('li', {},
    h('button', {
      class: 'food', 'data-focus': `food-${item.id}`, 'aria-pressed': String(item.use_up),
      onclick: everyTap(() => set(item, (now) => ({ use_up: !now.use_up }))),
    }, h('span', {}, item.name),
    item.use_up && h('small', { class: 'use-up' }, 'spotřebovat'),
    item.said_for > 0 ? h('small', {}, saidFor(item.said_for))
      : item.until && h('small', {}, boughtFor(item.dinners, item.until)),
    item.waits && !item.frozen && h('small', {}, 'na další večeři'),
    item.frozen && h('small', {}, 'v\u00a0mrazáku')),
    removal(item));
  const drawStock = keptRows((item) => item.id, row);
  const drawAlways = keptRows((item) => item.id, row);
  const drawGone = keptRows((item) => item.id, (item) => h('li', {},
    h('span', { class: 'food' }, item.name),
    h('span', { class: 'still' },
      h('button', {
        class: 'chip', 'data-focus': `keep-${item.id}`, 'aria-label': `${item.name}: ještě je`,
        onclick: () => set(item, () => ({ still_there: true })),
      }, 'Ještě je'),
      h('button', {
        class: 'chip', 'data-focus': `always-${item.id}`, 'aria-label': `${item.name}: máme vždycky`,
        onclick: () => inTurn(async () => draw(await post('/pantry', { names: item.name, always: true }))),
      }, 'Máme vždycky'),
      removal(item))));

  const draw = (items) => {
    shown = inOrderOf(shown, items);
    drawRows();
    settled.after(HELD_MS, () => {
      const ordered = markedFirst(shown);
      if (ordered.some((food, index) => food !== shown[index])) sliding(content, () => { shown = ordered; drawRows(); });
    });
  };
  const drawRows = () => {
    const items = shown;
    const here = items.filter((item) => !item.likely_gone && !item.always);
    const lasting = items.filter((item) => item.always);
    const past = items.filter((item) => item.likely_gone);
    empty.hidden = items.length > 0;
    hint.hidden = !here.length;
    gone.hidden = !past.length;
    goneTitle.say(`Asi už došlo (${past.length})`);
    drawStock(list, here);
    drawGone(goneList, past);
    always.hidden = !lasting.length;
    alwaysTitle.say(`Máme vždycky (${lasting.length})`);
    drawAlways(alwaysList, lasting);
  };

  const input = h('input', { id: 'food', required: true, autocomplete: 'off', enterkeyhint: 'done', placeholder: 'rýže, vejce, smetana' });
  // Does not wait for the food to be saved: the form would ignore the next one.
  const submit = () => {
    const names = input.value;
    input.value = '';
    input.focus();
    inTurn(async () => {
      try {
        const known = new Set(shown.filter((item) => item.always).map(({ id }) => id));
        draw(await post('/pantry', { names }));
        const lasting = shown.filter((item) => item.always && !known.has(item.id));
        if (lasting.length) notice(`Zapsáno do „Máme vždycky“: ${listed(lasting.map(({ name }) => name))}`);
      } catch (error) {
        input.value = [names, input.value].filter(Boolean).join(', ');
        throw error;
      }
    });
  };

  const content = h('section', {},
    h('h1', {}, 'Co je doma'),
    h('form', { class: 'inline', onsubmit: submit },
      h('label', { for: 'food' }, 'Suroviny oddělené čárkou'), input,
      h('button', { class: 'primary' }, 'Přidat')),
    empty, hint, list, gone, always,
    h('button', { class: 'plain', onclick: async () => { if (await askStaples()) draw(await get('/pantry')); } },
      'Co máme doma vždycky'));
  const settled = calmOf(content);
  const keep = keepFresh(content, () => get('/pantry'), draw);
  draw(await get('/pantry'));
  return content;
}
