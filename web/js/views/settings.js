import { post, put } from '../api.js';
import { h, notice } from '../dom.js';

export function settings({ settings: saved }) {
  const count = (value) => h('input', { type: 'number', inputmode: 'numeric', min: 1, max: 20, required: true, value });
  const two = count(saved.portions_two);
  const family = count(saved.portions_family);
  const submit = async (event) => {
    event.preventDefault();
    await put('/settings', { portions_two: two.valueAsNumber, portions_family: family.valueAsNumber });
    notice('Uloženo.');
  };
  const logout = async () => {
    await post('/logout');
    location.hash = '#/';
  };
  return h('section', {},
    h('h1', {}, 'Nastavení'),
    h('form', { onsubmit: submit },
      h('p', {}, 'Podle počtu porcí se přepočítávají recepty i nákup.'),
      h('div', { class: 'pair' },
        h('label', { class: 'field' }, 'Porcí pro dva', two),
        h('label', { class: 'field' }, 'Porcí pro rodinu', family)),
      h('div', { class: 'actions' }, h('button', { class: 'primary' }, 'Uložit'))),
    h('h2', {}, 'Tohle zařízení'),
    h('button', { onclick: logout }, 'Odhlásit'));
}
