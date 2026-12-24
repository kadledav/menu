import { Conflict, get, post, put } from '../api.js';
import { dotted, h, icon, notice, redraw } from '../dom.js';
import { minutes, plural, tied } from '../format.js';
import { photoField, thumb } from '../photo.js';

const fold = (text) => text.toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g, '');

const mealRow = (meal) => h('li', {},
  h('a', { href: `#/jidla/${meal.id}` },
    thumb(meal),
    h('span', {}, tied(meal.name),
      h('small', {}, dotted(
        minutes(meal.minutes), !meal.kids_eat && 'jen pro dospělé', !meal.ingredients && 'bez surovin')))));

export async function meals({ tip_count: tipCount }) {
  const all = await get('/meals');
  const list = h('ul', { class: 'meals' });
  // Drawn once: a search only picks from them, so no photo loads again.
  const rows = all.map((meal) => [fold(meal.name), mealRow(meal)]);
  const draw = (wanted) => {
    const found = rows.filter(([name]) => name.includes(fold(wanted.trim())));
    list.replaceChildren(...found.map(([, row]) => row));
    if (all.length && !found.length) list.append(h('li', { class: 'empty' }, 'Takové jídlo v seznamu není.'));
  };
  draw('');
  return h('section', {},
    h('header', { class: 'week-header' },
      h('div', {},
        h('h1', {}, 'Naše jídla'),
        h('p', { class: 'meta' }, plural(all.length, 'jídlo', 'jídla', 'jídel'))),
      h('a', { class: 'icon-button', href: '#/nastaveni', 'aria-label': 'Nastavení' }, icon('settings'))),
    all.length > 8 && h('input', {
      type: 'search', 'aria-label': 'Hledat jídlo', placeholder: 'Hledat', oninput: ({ target }) => draw(target.value),
    }),
    h('div', { class: all.length ? 'quiet' : 'actions' },
      h('a', { class: all.length ? 'button' : 'button primary', href: '#/jidla/nove' }, 'Přidat jídlo'),
      h('a', { class: 'button', href: '#/jidla/seznam' }, 'Přidat víc najednou')),
    tipCount > 0 && h('p', {}, h('a', { href: '#/jidla/tipy' }, `Tipy na nová jídla (${tipCount})`)),
    list);
}

/** Dishes nobody here cooked yet. */
export async function tips() {
  const all = await get('/tips');
  return h('section', {},
    h('h1', {}, 'Tipy na nová jídla'),
    h('p', {}, all.length
      ? 'Mezi vaše jídla se nepočítají. Nabídnou se jen při plánování týdne, když k němu chceš přidat něco nového.'
      : 'Žádné tipy tu nejsou.'),
    h('ul', { class: 'meals' }, all.map(mealRow)),
    h('div', { class: 'actions' }, h('a', { class: 'button', href: '#/jidla' }, 'Naše jídla')));
}

const field = (id, label, input, hint) => {
  input.id = id;
  if (hint) input.setAttribute('aria-describedby', `${id}-hint`);
  return h('div', { class: 'field' }, h('label', { for: id }, label), input,
    hint && h('small', { id: `${id}-hint` }, hint));
};

export async function mealForm({ portions }, id) {
  const meal = id ? await get(`/meals/${id}`) : {
    name: '', servings: portions.recipe, minutes: null, kids_eat: true, ingredients: '', steps: '',
  };
  const name = h('input', { required: true, maxlength: 120, value: meal.name, autocomplete: 'off' });
  const time = h('input', { type: 'number', inputmode: 'numeric', min: 1, max: 1440, value: meal.minutes });
  const servings = h('input', { type: 'number', inputmode: 'numeric', min: 1, max: 50, required: true, value: meal.servings });
  const kids = h('input', { type: 'checkbox', checked: meal.kids_eat });
  const ingredients = h('textarea', { rows: 8, placeholder: '500 g mouka\n3 vejce\nmléko 250 ml\nsůl' }, meal.ingredients);
  const steps = h('textarea', { rows: 8 }, meal.steps);
  const alike = similarMeals(meal);
  const conflict = h('div', { class: 'conflict', role: 'alert' });
  const picture = photoField(meal);
  const button = h('button', { class: 'primary' }, 'Uložit');
  // The server knows by it that a repeated attempt is the same new meal.
  const formKey = [...crypto.getRandomValues(new Uint8Array(16))].join('-');
  let { revision } = meal;
  let saved = id;

  const send = async (data) => {
    if (!saved) {
      const added = await post('/meals', { ...data, form_key: formKey });
      ({ id: saved, revision } = added);
      if (!added.again) return;
      // An earlier attempt got through and only its answer was lost.
    }
    ({ revision } = await put(`/meals/${saved}`, { ...data, revision }));
  };

  const save = async () => {
    await picture.ready();
    const data = {
      name: name.value, servings: servings.valueAsNumber, minutes: time.value ? time.valueAsNumber : null,
      kids_eat: kids.checked, ingredients: ingredients.value, steps: steps.value, group: alike.group(),
    };
    try {
      await send(data);
      await picture.save(saved);
    } catch (error) {
      if (!(error instanceof Conflict)) throw error;
      const newer = await get(`/meals/${saved}`);
      revision = newer.revision;
      redraw(conflict, newerVersion(newer, data, picture.newer(newer)));
      conflict.scrollIntoView({ block: 'start' });
      return;
    }
    notice('Uloženo.');
    location.replace(`#/jidla/${saved}`);
  };

  const submit = async (event) => {
    event.preventDefault();
    button.textContent = 'Ukládá se…';
    try {
      await save();
    } finally {
      button.textContent = 'Uložit';
    }
  };
  return h('section', {},
    h('h1', {}, id ? 'Upravit jídlo' : 'Nové jídlo'),
    h('form', { onsubmit: submit },
      field('name', 'Název', name),
      picture.element,
      h('div', { class: 'pair' },
        field('time', 'Minut vaření', time),
        field('servings', 'Recept je na porcí', servings)),
      h('label', { class: 'check' }, kids, h('span', {}, 'Jedí to i děti')),
      field('ingredients', 'Suroviny', ingredients,
        'Každá na vlastní řádek. Piš je v základním tvaru („mléko 250 ml“), v nákupu se pak správně sečtou.'),
      field('steps', 'Postup', steps, 'Každý krok na vlastní řádek.'),
      h('details', {},
        h('summary', {}, 'Podobná jídla'),
        alike.element),
      conflict,
      h('div', { class: 'actions' },
        button,
        h('a', { class: 'button', href: id ? `#/jidla/${id}` : '#/jidla' }, 'Zrušit'))));
}

/**
 * The group of a meal. It may be a mere mark from an import, so where it joins
 * other meals, their names are shown and not the word.
 */
function similarMeals({ group, alike }) {
  if (!alike?.length) {
    const word = h('input', { maxlength: 60, value: group, autocomplete: 'off', autocapitalize: 'none' });
    return {
      group: () => word.value,
      element: field('group', 'Skupina', word,
        'Nepovinné. Jídla se stejným slovem, třeba „steak“, se nenabízejí dřív než po dvou týdnech.'),
    };
  }
  const belongs = h('input', { type: 'checkbox', checked: true });
  return {
    group: () => (belongs.checked ? group : ''),
    element: h('div', { class: 'field' },
      h('label', { class: 'check' }, belongs, h('span', {}, 'Patří k podobným jídlům: ', alike.map(tied).join(', '))),
      h('small', {}, 'Nenabízejí se dřív než po dvou týdnech od sebe.')),
  };
}

/** What somebody else saved meanwhile, where it differs from `typed`; `picture` is about the photo. */
function newerVersion(newer, typed, picture) {
  const shown = (key, value) => (key === 'kids_eat' ? (value ? 'ano' : 'ne') : String(value ?? ''));
  const nameOf = (key) => (key === 'group' && newer.alike.length
    ? `stejná jako ${newer.alike.join(', ')}` : shown(key, newer[key]));
  const fields = [
    ['name', 'Název'], ['minutes', 'Minut vaření'], ['servings', 'Recept je na porcí'],
    ['kids_eat', 'Jedí to i děti'], ['ingredients', 'Suroviny'], ['steps', 'Postup'], ['group', 'Skupina'],
  ].filter(([key]) => shown(key, newer[key]) !== shown(key, typed[key]).trim());
  return [
    h('h2', {}, 'Recept mezitím upravil někdo jiný'),
    h('p', {}, fields.length
      ? 'Tvoje úpravy zatím nejsou uložené, nahoře ale zůstaly. Níž je, v čem se liší to, co uložil někdo jiný. '
        + 'Co z toho chceš zachovat, přepiš nahoru a dej Uložit znovu.'
      : picture
        ? 'Text receptu se neliší, jen fotka.'
        : 'Uložil to samé co ty, takže není co doplnit. Stačí dát Uložit znovu.'),
    picture,
    ...fields.map(([key, label]) => {
      const text = nameOf(key);
      return field(`newer-${key}`, `${label} (uložil někdo jiný)`, key === 'ingredients' || key === 'steps'
        ? h('textarea', { rows: 5, readonly: true }, text)
        : h('input', { readonly: true, value: text }));
    }),
  ];
}

export function namesForm() {
  const names = h('textarea', { rows: 12, required: true, placeholder: 'Svíčková\nŠpagety s rajčaty\nČočka na kyselo' });
  const kids = h('input', { type: 'checkbox', checked: true });
  const submit = async (event) => {
    event.preventDefault();
    const { added, skipped } = await post('/meals/names', { names: names.value, kids_eat: kids.checked });
    notice(`Přidáno: ${added}.${skipped ? ` Už v seznamu bylo: ${skipped}.` : ''}`);
    location.hash = '#/jidla';
  };
  return h('section', {},
    h('h1', {}, 'Přidat víc jídel'),
    h('form', { onsubmit: submit },
      field('names', 'Názvy jídel', names, 'Každé na vlastní řádek. Suroviny a postup doplníš u jídla později.'),
      h('label', { class: 'check' }, kids, h('span', {}, 'Jedí je i děti')),
      h('div', { class: 'actions' },
        h('button', { class: 'primary' }, 'Přidat jídla'),
        h('a', { class: 'button', href: '#/jidla' }, 'Zrušit'))));
}
