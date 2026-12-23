import { get, post, put } from '../api.js';
import { h, notice } from '../dom.js';
import { weekHeader } from './week.js';

export async function shopping({ monday: current }, asked) {
  const monday = asked ?? current;
  const path = `/shopping/${monday}`;
  const body = h('div', {});

  const row = (item, redraw) => h('li', {},
    h('label', { class: 'check' },
      h('input', {
        type: 'checkbox', checked: item.bought,
        onchange: async ({ target }) => {
          item.bought = target.checked;
          redraw();
          await put(path, { key: item.key, bought: item.bought });
        },
      }),
      h('span', {}, item.name, h('small', {}, item.meals.join(', '))),
      h('span', { class: 'quantity' }, item.quantity ?? '')));

  const draw = (items) => {
    const needed = items.filter((item) => !item.at_home);
    const home = items.filter((item) => item.at_home);
    const stock = h('button', {
      onclick: async () => {
        draw(await post(`${path}/stock`));
        notice('Koupené suroviny jsou teď v seznamu Doma.');
      },
    }, 'Koupené přesunout do Doma');
    const redraw = () => { stock.hidden = !needed.some((item) => item.bought); };
    redraw();
    if (!items.length) {
      body.replaceChildren(
        h('p', {}, 'Seznam se skládá ze surovin naplánovaných jídel. Zatím v něm nic není.'),
        h('a', { class: 'button', href: `#/tyden/${monday}` }, 'Otevřít jídelníček'));
      return;
    }
    body.replaceChildren(...[
      needed.length > 0
        ? h('ul', { class: 'shopping' }, needed.map((item) => row(item, redraw)))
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
  return h('section', {}, weekHeader('Nákup', 'nakup', monday), body);
}
