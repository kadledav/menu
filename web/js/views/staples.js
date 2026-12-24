// What is always at home: each food is asked about once, over the shopping list, and any
// time from the list of what is at home.

import { get, post } from '../api.js';
import { everyTap, h, keptRows, sheet } from '../dom.js';
import { plural } from '../format.js';

/** So many can be looked over in a few seconds. A few more are not worth another question. */
const AT_ONCE = 12;
const MOST_AT_ONCE = 16;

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
 * `answered` draws the list again.
 *
 * It asks once per visit. A second tap that comes in a hurry would else say yes to
 * the next foods, which nobody has read, and the list would never ask for them.
 */
export function staplesCard(answered) {
  const { element: list, draw, chosen } = foods();
  /** All that nobody was asked about, the most used ones first, and those of them shown. */
  let all = [];
  let shown = [];
  let isAnswered = false;
  const save = async (names, asked) => {
    // It stays where it is until no finger is near, and takes no taps.
    element.inert = true;
    try {
      await post('/staples', { names, asked });
    } catch (error) {
      element.inert = false;
      throw error;
    }
    isAnswered = true;
    await answered();
  };
  const more = h('p', { class: 'meta' });
  const element = h('div', { class: 'staples' },
    h('h2', {}, 'Máte tohle doma vždycky?'),
    h('p', { class: 'meta' }, 'Co doma nemíváte, klepnutím zrušte. Zbytek už do nákupu psát nebudeme.'),
    list,
    more,
    h('div', { class: 'actions' },
      h('button', { class: 'primary', onclick: () => save(chosen(), shown) }, 'Vybrané máme'),
      h('button', { onclick: () => save([], all) }, 'Už se neptat')));
  return {
    element,
    draw: (names) => {
      element.hidden = isAnswered || !names.length;
      if (element.inert) return;
      all = names;
      shown = names.length > MOST_AT_ONCE ? names.slice(0, AT_ONCE) : names;
      const left = names.length - shown.length;
      more.hidden = !left;
      more.textContent = `Příště se zeptáme ještě na ${plural(left, 'věc', 'věci', 'věcí')}.`;
      draw(shown, shown);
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
      h('p', { class: 'meta' }, 'Co je vybrané, se nekupuje. Klepnutím to změníte.'),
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
