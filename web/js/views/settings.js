import { Unreachable, get, post, put } from '../api.js';
import { choices, h, notice } from '../dom.js';
import { onPortions, tied } from '../format.js';
import { logOutHere } from '../household.js';
import { shop } from '../shop.js';

export function settings({ settings: saved, portions: counted }) {
  const count = (value, min) => h('input', {
    type: 'number', inputmode: 'numeric', min, max: 20, required: true, value,
  });
  const adults = count(saved.adults, 1);
  const children = count(saved.children, 0);
  let whole = saved.child_eats_whole;
  const result = h('p', { class: 'meta', role: 'status' });
  const explain = ({ two, family }) => {
    result.textContent = tied(`Pro dva se počítá ${onPortions(two)}, pro rodinu ${onPortions(family)}.`);
  };
  explain(counted);
  const submit = async (event) => {
    event.preventDefault();
    await put('/settings', {
      adults: adults.valueAsNumber, children: children.valueAsNumber, child_eats_whole: whole,
    });
    explain((await get('/start')).portions);
    notice('Uloženo.');
  };
  const logout = async () => {
    try {
      await shop.finish();
    } catch (error) {
      if (!(error instanceof Unreachable)) throw error;
      notice('Teď to nejde. Část nákupu ještě čeká na odeslání.');
      return;
    }
    await post('/logout');
    logOutHere();
    location.hash = '#/';
  };
  return h('section', {},
    h('h1', {}, 'Nastavení'),
    h('form', { onsubmit: submit },
      h('p', {}, 'Podle toho, kolik vás je, se přepočítávají recepty i nákup.'),
      h('div', { class: 'pair' },
        h('label', { class: 'field' }, 'Dospělí', adults),
        h('label', { class: 'field' }, 'Děti', children)),
      choices({
        name: 'child', legend: 'Kolik sní dítě?', value: whole ? 'whole' : 'half',
        options: [['half', 'Půl porce'], ['whole', 'Celou porci']],
        onpick: (value) => { whole = value === 'whole'; },
      }),
      result,
      h('div', { class: 'actions' }, h('button', { class: 'primary' }, 'Uložit'))),
    h('h2', {}, 'Nápověda'),
    h('p', { class: 'meta' }, 'Večeře, plán, nákup a\u00a0vaření krok za krokem.'),
    h('a', { class: 'button', href: '#/navod' }, 'Jak to funguje'),
    h('h2', {}, 'Tohle zařízení'),
    h('button', { onclick: logout }, 'Odhlásit'));
}
