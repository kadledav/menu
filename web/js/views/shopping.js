import { Conflict, get, post, put } from '../api.js';
import { h, notice } from '../dom.js';
import { tied } from '../format.js';
import { weekHeader } from './week.js';

export async function shopping({ monday: current }, asked) {
  const monday = asked ?? current;
  const path = `/shopping/${monday}`;
  const body = h('div', {});
  // Ticks are saved one after another, so the last tap is the one that stays.
  let saving = Promise.resolve();
  const save = (item) => {
    const change = { key: item.key, bought: item.bought, need: item.need };
    saving = saving.catch(() => {}).then(() => put(path, change));
    return saving;
  };

  const row = (item, update) => {
    // What the server knows; the box shows it again when a tap fails.
    let saved = item.bought;
    let taps = 0;
    const tick = async ({ target }) => {
      const tap = ++taps;
      const wanted = target.checked;
      item.bought = wanted;
      update();
      try {
        await save(item);
        saved = wanted;
      } catch (error) {
        if (!(error instanceof Conflict)) throw error;
        await saving.catch(() => {});
        draw(await get(path));
        notice(error.message);
      } finally {
        // The box must not claim what was not saved; a later tap decides itself.
        if (tap === taps) {
          item.bought = target.checked = saved;
          update();
        }
      }
    };
    return h('li', {},
      h('label', { class: 'check' },
        h('input', { type: 'checkbox', checked: item.bought, onchange: tick }),
        h('span', {}, item.name, h('small', {}, item.meals.map(tied).join(', ') || 'koupeno dřív')),
        h('span', { class: 'quantity' }, item.quantity ?? '')));
  };

  const draw = (items) => {
    const needed = items.filter((item) => !item.at_home);
    const home = items.filter((item) => item.at_home);
    const stock = h('button', {
      onclick: async () => {
        await saving.catch(() => {});
        const keys = needed.filter((item) => item.bought).map((item) => item.key);
        const rest = await post(`${path}/stock`, { keys });
        draw(rest);
        notice(rest.some((item) => item.bought && keys.includes(item.key))
          ? 'Přesunuto. Co zůstalo zaškrtnuté, se do seznamu Doma zapsat nedá.'
          : 'Koupené suroviny jsou teď v seznamu Doma.');
      },
    }, 'Koupené přesunout do Doma');
    const update = () => { stock.hidden = !needed.some((item) => item.bought); };
    update();
    if (!items.length) {
      body.replaceChildren(
        h('p', {}, 'Seznam se skládá ze surovin naplánovaných jídel. Zatím v něm nic není.'),
        h('a', { class: 'button', href: `#/tyden/${monday}` }, 'Otevřít jídelníček'));
      return;
    }
    body.replaceChildren(...[
      needed.length > 0
        ? h('ul', { class: 'shopping' }, needed.map((item) => row(item, update)))
        : h('p', {}, 'Všechno potřebné je doma.'),
      stock,
      home.length > 0 && h('div', {},
        h('h2', {}, 'Doma už je'),
        h('p', { class: 'meta' }, 'Jen zkontroluj, jestli to bude stačit.'),
        h('ul', { class: 'ingredients' }, home.map((item) => h('li', {},
          h('span', { class: 'quantity' }, item.quantity ?? ''), h('span', {}, item.name))))),
    ].filter(Boolean));
  };

  draw(await get(path));
  return h('section', {}, weekHeader('Nákup', 'nakup', monday, current), body);
}
