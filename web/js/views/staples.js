// What is always at home: asked about once over the shopping list, and any time
// from the list of what is at home.

import { get, post } from '../api.js';
import { everyTap, h, keptRows, sheet } from '../dom.js';

/** Foods to choose from; all of them are chosen at first when `on`. */
function foods(on) {
  const element = h('ul', { class: 'chips' });
  const rows = keptRows((food) => food.name, (food) => {
    const button = h('button', {
      type: 'button', class: 'chip', 'data-focus': `staple-${food.name}`, 'aria-pressed': String(on),
      onclick: everyTap(() => {
        const isOn = button.getAttribute('aria-pressed') !== 'true';
        button.setAttribute('aria-pressed', String(isOn));
      }),
    }, food.name);
    return h('li', {}, button);
  });
  return {
    element,
    draw: (names) => rows(element, names.map((name) => ({ name }))),
    chosen: () => [...element.querySelectorAll('[aria-pressed="true"]')].map((button) => button.textContent),
  };
}

/**
 * The question over the shopping list; hidden when there is nothing to ask.
 * `answer` runs the saving given to it and draws the list again.
 */
export function staplesCard(answer) {
  const { element: list, draw, chosen } = foods(true);
  const save = (names) => answer(() => post('/staples', { names }));
  const element = h('div', { class: 'staples' },
    h('h2', {}, 'Máte tohle doma vždycky?'),
    h('p', { class: 'meta' }, 'Co necháš vybrané, přejde do Doma a\u00a0v\u00a0nákupu už nebude.'),
    list,
    h('div', { class: 'actions' },
      h('button', { class: 'primary', onclick: () => save(chosen()) }, 'Vybrané máme'),
      h('button', { onclick: () => save([]) }, 'Už se neptat')));
  return {
    element,
    draw: (names) => {
      element.hidden = !names.length;
      draw(names);
    },
  };
}

/** The same any time later. Says whether something was added. */
export async function askStaples() {
  const names = await get('/staples');
  let isAdded = false;
  await sheet('Co máme doma vždycky', (close) => {
    if (!names.length) return h('p', {}, 'Sůl, olej, mouka a koření z vašich receptů už v seznamu jsou.');
    const { element, draw, chosen } = foods(false);
    draw(names);
    return h('div', {},
      h('p', { class: 'meta' }, 'Klepni na to, co nikdy nedojde. V nákupu už to nebude.'),
      element,
      h('div', { class: 'actions' }, h('button', {
        class: 'primary',
        onclick: async () => {
          const picked = chosen();
          if (picked.length) {
            await post('/staples', { names: picked });
            isAdded = true;
          }
          close();
        },
      }, 'Přidat do Doma')));
  });
  return isAdded;
}
