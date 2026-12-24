// Who eats one evening and for how many it is cooked.

import { choices, h } from '../dom.js';
import { WHO, plural } from '../format.js';
import { portionsField } from './portions.js';

/** "2 dospělí + 2 děti po půl porci" */
function household(who, { adults, children, child_eats_whole: whole }) {
  const parents = plural(adults, 'dospělý', 'dospělí', 'dospělých');
  if (who !== 'family' || !children) return parents;
  return `${parents} + ${plural(children, 'dítě', 'děti', 'dětí')}${whole ? '' : ' po půl porci'}`;
}

/** The fields for the `day`; the household and its usual portions come from the start. */
export function eatersField(day, { settings, portions: usual }) {
  let { who } = day;
  const cooked = portionsField(usual[who] ?? usual.family, day.portions);
  const why = h('p', { class: 'meta' });
  const update = () => {
    cooked.element.hidden = who === 'nobody';
    why.hidden = who === 'nobody';
    if (who === 'nobody') return;
    const count = usual[who].toLocaleString('cs-CZ');
    why.textContent = `Obvykle ${count}: ${household(who, settings)}.`;
  };
  update();
  return {
    element: h('div', { class: 'fields' },
      choices({
        name: 'who', legend: 'Kdo večeří?', options: WHO, value: who,
        onpick: (value) => {
          who = value;
          if (who !== 'nobody') cooked.reset(usual[who]);
          update();
        },
      }),
      cooked.element, why),
    who: () => who,
    portions: () => (who === 'nobody' ? null : cooked.chosen()),
  };
}
