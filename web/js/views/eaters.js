// Who eats one evening and for how many it is cooked.

import { choices, h } from '../dom.js';
import { WHO, alsoOn, plural } from '../format.js';
import { portionsField } from './portions.js';

/** "2 dospělí + 2 děti po půl porci" */
function household(who, { adults, children, child_eats_whole: whole }) {
  const parents = plural(adults, 'dospělý', 'dospělí', 'dospělých');
  if (who !== 'family' || !children) return parents;
  return `${parents} + ${plural(children, 'dítě', 'děti', 'dětí')}${whole ? '' : ' po půl porci'}`;
}

/** The fields for the `day`, with whether its dinner is to be without meat; the household and its usual portions come from the start. */
export function eatersField(day, { today, settings, portions: usual }) {
  let { who } = day;
  const cooked = portionsField(usual[who] ?? usual.family, day.portions);
  const why = h('p', { class: 'meta' });
  const box = h('input', { type: 'checkbox', checked: day.is_meatless });
  const meatless = h('label', { class: 'check' }, box, h('span', {}, 'Bez masa'));
  /** What the portions mean for a dish that is cooked for two evenings. */
  const together = () => {
    if (day.again) return ` Vaří se ${alsoOn(day.again)}, ty porce se přičtou.`;
    if (!day.cooked_on) return '';
    return day.cooked_on < today ? ' Už je uvařeno: víc se nevaří ani nekupuje.' : ' Vaří se dřív, ty porce se přičtou.';
  };
  const update = () => {
    cooked.element.hidden = who === 'nobody';
    why.hidden = who === 'nobody';
    meatless.hidden = who === 'nobody';
    if (who === 'nobody') return;
    const count = usual[who].toLocaleString('cs-CZ');
    why.textContent = `Obvykle ${count}: ${household(who, settings)}.${together()}`;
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
      cooked.element, why, meatless),
    who: () => who,
    portions: () => (who === 'nobody' ? null : cooked.chosen()),
    isMeatless: () => (who === 'nobody' ? Boolean(day.is_meatless) : box.checked),
  };
}
