import { Conflict, get, post, put } from '../api.js';
import { h, keptRows, notice } from '../dom.js';
import { fewNames, tied } from '../format.js';
import { keepFresh } from '../refresh.js';
import { staplesCard } from './staples.js';
import { weekHeader } from './week.js';

export async function shopping({ monday: current }, asked) {
  const monday = asked ?? (await get('/shopping')).monday;
  const path = `/shopping/${monday}`;
  let needed = [];
  // Ticks are saved one after another, so the last tap is the one that stays.
  let saving = Promise.resolve();
  const save = (item) => {
    const change = { key: item.key, bought: item.bought, need: item.need };
    saving = saving.catch(() => {}).then(() => put(path, change));
    return saving;
  };

  const toBuy = keptRows((item) => item.key, (item) => {
    // What the server knows; the box shows it again when a tap fails.
    let saved = item.bought;
    let taps = 0;
    const tick = ({ target }) => change(async () => {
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
    });
    return h('li', {},
      h('label', { class: 'check' },
        h('input', { type: 'checkbox', checked: item.bought, 'data-focus': item.key, onchange: tick }),
        h('span', {}, item.name, h('small', {}, fewNames(item.meals.map(tied)) || 'koupeno dřív')),
        h('span', { class: 'quantity' }, item.quantity ?? '')));
  });
  const atHome = keptRows((item) => item.key, (item) =>
    h('li', {}, h('span', { class: 'quantity' }, item.quantity ?? ''), h('span', {}, item.name)));
  const incomplete = keptRows((meal) => meal.id, (meal) =>
    h('li', {}, h('a', { href: `#/jidla/${meal.id}/upravit` }, tied(meal.name))));

  const move = () => change(async () => {
    await saving.catch(() => {});
    const keys = needed.filter((item) => item.bought).map((item) => item.key);
    const rest = await post(`${path}/stock`, { keys });
    draw(rest);
    notice(rest.items.some((item) => item.bought && keys.includes(item.key))
      ? 'Přesunuto. Co zůstalo zaškrtnuté, se do seznamu Doma zapsat nedá.'
      : 'Koupené suroviny jsou teď v seznamu Doma.');
  });

  const list = h('ul', { class: 'shopping' });
  const stock = h('button', { onclick: move }, 'Koupené přesunout do Doma');
  const nothing = h('div', {},
    h('p', {}, 'Seznam se skládá ze surovin naplánovaných jídel. Zatím v něm nic není.'),
    h('a', { class: 'button', href: `#/tyden/${monday}` }, 'Otevřít jídelníček'));
  const complete = h('p', {}, 'Všechno potřebné je doma.');
  const homeList = h('ul', { class: 'ingredients' });
  const homeTitle = h('summary', {});
  const home = h('details', {}, homeTitle,
    h('p', { class: 'meta' }, 'Jen zkontroluj, jestli to bude stačit.'),
    homeList);
  const missingList = h('ul', { class: 'names' });
  const missing = h('div', { class: 'missing' }, h('span', {}, 'U těchto jídel chybí suroviny: '), missingList);

  const staples = staplesCard((save) => change(async () => {
    await saving.catch(() => {});
    await save();
    draw(await get(path));
  }));

  const update = () => { stock.hidden = !needed.some((item) => item.bought); };
  const draw = ({ items, without_ingredients: without, staples: usual }) => {
    needed = toBuy(list, items.filter((item) => !item.at_home));
    const stocked = items.filter((item) => item.at_home);
    atHome(homeList, stocked);
    homeTitle.textContent = `Doma už je (${stocked.length})`;
    staples.draw(usual);
    incomplete(missingList, without);
    list.hidden = !needed.length;
    home.hidden = !stocked.length;
    missing.hidden = !without.length;
    complete.hidden = !stocked.length || needed.length > 0;
    nothing.hidden = items.length > 0 || without.length > 0;
    update();
  };

  const content = h('section', {}, weekHeader('Nákup', 'nakup', monday, current),
    nothing, complete, staples.element, list, stock, missing, home);
  const change = keepFresh(content, () => get(path), draw);
  draw(await get(path));
  return content;
}
