// What is always at home: asked about once over the shopping list, and any time
// from the list of what is at home.

import { get, post } from '../api.js';
import { everyTap, h, keptRows, sheet } from '../dom.js';

/** Foods to choose from, by name; those that are `on` are chosen at first. */
function foods() {
  const element = h('ul', { class: 'chips' });
  const rows = keptRows((food) => food.name, (food) => {
    const button = h('button', {
      type: 'button', class: 'chip', 'data-focus': `staple-${food.name}`, 'aria-pressed': String(food.on),
      onclick: everyTap(() => {
        const isOn = button.getAttribute('aria-pressed') !== 'true';
        button.setAttribute('aria-pressed', String(isOn));
      }),
    }, food.name);
    return h('li', {}, button);
  });
  return {
    element,
    draw: (names, on) => rows(element, names.map((name) => ({ name, on: on.includes(name) }))),
    chosen: () => [...element.querySelectorAll('[aria-pressed="true"]')].map((button) => button.textContent),
  };
}

/**
 * The question over the shopping list; hidden when there is nothing to ask.
 * `answer` runs the saving given to it and draws the list again.
 */
export function staplesCard(answer) {
  const { element: list, draw, chosen } = foods();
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
      draw(names, names);
    },
  };
}

/** The same any time later, also to take a food back. Says whether something changed. */
export async function askStaples() {
  const { always, missing } = await get('/staples');
  const known = always.map(({ name }) => name);
  let isChanged = false;
  await sheet('Co máme doma vždycky', (close) => {
    if (!known.length && !missing.length) return h('p', {}, 'Zatím nic. Sůl, olej, mouku a\u00a0koření sem nabídnou vaše recepty.');
    const { element, draw, chosen } = foods();
    draw([...known, ...missing.filter((name) => !known.includes(name))], known);
    return h('div', {},
      h('p', { class: 'meta' }, 'Co je vybrané, se nekupuje. Klepnutím to změníš.'),
      element,
      h('div', { class: 'actions' }, h('button', {
        class: 'primary',
        onclick: async () => {
          const picked = chosen();
          const names = picked.filter((name) => !known.includes(name));
          const removed = always.filter(({ name }) => !picked.includes(name))
            .map(({ id, revision }) => ({ id, revision }));
          if (names.length || removed.length) {
            await post('/staples', { names, removed });
            isChanged = true;
          }
          close();
        },
      }, 'Uložit')));
  });
  return isChanged;
}
