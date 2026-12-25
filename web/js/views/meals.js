import { Conflict, get, post, put } from '../api.js';
import { choices, dotted, h, icon, notice, redraw } from '../dom.js';
import { minutes, plural, tied } from '../format.js';
import { pasteStatus } from '../paste.js';
import { photoField, thumb } from '../photo.js';
import { keepWords, placeOf } from '../place.js';

const LIST = 'jidla';
/** While somebody types, the server is asked only now and then. */
const TYPING_MS = 150;

const mealRow = (meal, ...notes) => h('li', {},
  h('a', { href: `#/jidla/${meal.id}` },
    thumb(meal),
    h('span', {}, tied(meal.name),
      h('small', {}, dotted(
        minutes(meal.minutes), !meal.kids_eat && 'jen pro dospělé', !meal.has_ingredients && 'bez surovin', meal.taste === 'never' && 'nenabízí se')),
      notes)));

export async function meals({ tip_count: tipCount }) {
  const all = await get('/meals?brief=true');
  const list = h('ul', { class: 'meals' });
  // Drawn once: a search only picks from them, so no photo loads again.
  const rows = new Map(all.map((meal) => {
    const why = h('small', { class: 'because' });
    return [meal.id, { row: mealRow(meal, why), why }];
  }));
  const draw = (found) => {
    list.replaceChildren(...found.filter(({ id }) => rows.has(id)).map(({ id, because }) => {
      const { row, why } = rows.get(id);
      why.textContent = because.length ? `v\u00a0surovinách: ${because.join(', ')}` : '';
      return row;
    }));
    if (all.length && !found.length) list.append(h('li', { class: 'empty' }, 'Takové jídlo v seznamu není.'));
  };
  const everything = all.map(({ id }) => ({ id, because: [] }));
  const find = (words) => get(`/meals/found?words=${encodeURIComponent(words)}`);
  const { words: asked } = placeOf(LIST);
  draw(asked.trim() ? await find(asked) : everything);
  keepWords(LIST, asked);
  let turn = 0;
  let typing = 0;
  const search = (words) => {
    const asked = ++turn;
    keepWords(LIST, words);
    clearTimeout(typing);
    if (!words.trim()) draw(everything);
    else {
      typing = setTimeout(async () => {
        const found = await find(words);
        // Meanwhile somebody typed on.
        if (asked === turn) draw(found);
      }, TYPING_MS);
    }
  };
  return h('section', {},
    h('header', { class: 'week-header' },
      h('div', {},
        h('h1', {}, 'Naše jídla'),
        h('p', { class: 'meta' }, plural(all.length, 'jídlo', 'jídla', 'jídel'))),
      h('a', { class: 'icon-button', href: '#/nastaveni', 'aria-label': 'Nastavení' }, icon('settings'))),
    all.length > 8 && h('input', {
      type: 'search', 'aria-label': 'Hledat jídlo nebo surovinu', placeholder: 'Hledat jídlo nebo surovinu', maxlength: 100, value: asked,
      oninput: ({ target }) => search(target.value),
    }),
    h('div', { class: all.length ? 'quiet' : 'actions' },
      h('a', { class: all.length ? 'button' : 'button primary', href: '#/jidla/nove' }, 'Přidat jídlo'),
      !all.length && h('a', { class: 'button', href: '#/jidla/seznam' }, 'Přidat víc najednou'),
      tipCount > 0 && h('a', { class: 'button', href: '#/jidla/tipy' }, `Tipy na jídla (${tipCount})`)),
    list);
}

/** Dishes nobody here cooked yet. */
export async function tips() {
  const all = await get('/tips?brief=true');
  return h('section', {},
    h('h1', {}, 'Tipy na nová jídla'),
    h('p', {}, all.length
      ? 'Mezi vaše jídla se nepočítají. Nabídnou se jen při plánování týdne s\u00a0volbou „Přidat i něco nového“.'
      : 'Žádné tipy tu nejsou.'),
    h('ul', { class: 'meals' }, all.map((meal) => mealRow(meal))),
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
  const pasted = pastedRecipe({ name, time, servings, ingredients, steps }, !meal.ingredients);
  const alike = similarMeals(meal);
  const meatless = withoutMeat(meal);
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
    await Promise.all([picture.ready(), pasted.ready()]);
    const data = {
      name: name.value, servings: servings.valueAsNumber, minutes: time.value ? time.valueAsNumber : null,
      kids_eat: kids.checked, ingredients: ingredients.value, steps: steps.value, group: alike.group(), meatless: meatless.chosen(),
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
      !meal.ingredients && !meal.steps && pasted.element,
      pasted.status,
      field('name', 'Název', name),
      picture.element,
      h('div', { class: 'pair' },
        field('time', 'Doba vaření (min)', time),
        field('servings', 'Počet porcí', servings)),
      h('label', { class: 'check' }, kids, h('span', {}, 'Jedí to i děti')),
      field('ingredients', 'Suroviny', ingredients,
        'Každá na vlastní řádek. Pište je v základním tvaru („mléko 250 ml“), v nákupu se pak správně sečtou.'),
      field('steps', 'Postup', steps, 'Každý krok na vlastní řádek.'),
      meatless.element,
      h('details', {},
        h('summary', {}, 'Podobná jídla'),
        alike.element),
      conflict,
      h('div', { class: 'actions' },
        button,
        h('a', { class: 'button', href: id ? `#/jidla/${id}` : '#/jidla' }, 'Zrušit'))),
    !id && h('p', {}, h('a', { href: '#/jidla/seznam' }, 'Přidat víc jídel najednou')));
}

/**
 * A whole recipe copied from a page goes to the fields it belongs to, whichever of them it
 * was put in. What somebody wrote there stays. The number of portions is only a guess in
 * a recipe that `isNew`.
 */
function pastedRecipe({ name, time, servings, ingredients, steps }, isNew) {
  const whole = h('textarea', { rows: 4, placeholder: 'Zkopírujte celý text z\u00a0webu a\u00a0vložte ho sem. Rozdělí se sám.' });
  const status = h('p', { class: 'meta pasted', role: 'status' });
  // What was put in the fields by this, and may be put there again in another way.
  const filled = new Map(isNew ? [[servings, servings.value]] : []);
  const isFree = (input) => !input.value.trim() || input.value === filled.get(input);
  /** Did it put the value in? */
  const fill = (input, value) => {
    if (!value || !isFree(input)) return false;
    input.value = value;
    filled.set(input, input.value);
    return true;
  };
  let pending = Promise.resolve();
  let turn = 0;

  const spread = (read, isAsked) => {
    const isFilled = { servings: fill(servings, read.servings) };
    if (!isAsked) return;
    isFilled.name = fill(name, read.name);
    isFilled.time = fill(time, read.minutes);
    isFilled.ingredients = fill(ingredients, read.ingredients);
    isFilled.steps = fill(steps, read.steps);
    status.textContent = pasteStatus(read, isFilled);
  };
  /** `isAsked` by the answer: is it to be spread to all the fields? */
  const read = (text, isAsked) => {
    const asked = ++turn;
    pending = post('/meals/read', { text }).then((answer) => {
      if (asked === turn) spread(answer, isAsked(answer));
    }, (error) => {
      status.textContent = `${error.message} Suroviny a\u00a0postup můžete vložit níž.`;
    });
  };

  let typing = 0;
  const readWhole = () => {
    clearTimeout(typing);
    typing = 0;
    read(whole.value, () => true);
  };
  whole.addEventListener('input', () => {
    clearTimeout(typing);
    typing = whole.value.trim() ? setTimeout(readWhole, TYPING_MS) : 0;
  });
  for (const input of [ingredients, steps]) {
    input.addEventListener('paste', () => {
      const isAlone = isFree(input);
      // Once it is in the field.
      setTimeout(() => {
        if (isAlone) filled.set(input, input.value);
        if (input.value.trim()) read(input.value, (answer) => isAlone && answer.is_whole);
      });
    });
  }
  return {
    element: field('whole', 'Vložit celý recept', whole),
    status,
    /** Resolves when nothing is being read any more. */
    ready: () => {
      if (typing) readWhole();
      return pending;
    },
  };
}

const MEATLESS = [[null, 'podle surovin'], [true, 'ano'], [false, 'ne']];
const meatlessWord = (value) => MEATLESS.find(([known]) => known === (value ?? null))[1];

/** Its ingredients say whether it is without meat, and a person who knows better. */
function withoutMeat({ meatless = null }) {
  let value = meatless;
  const title = h('summary', {}, `Bez masa: ${meatlessWord(value)}`);
  return {
    chosen: () => value,
    element: h('details', {}, title,
      choices({
        name: 'meatless', legend: 'Je to jídlo bez masa?', options: MEATLESS.map(([key, word]) => [String(key), word[0].toUpperCase() + word.slice(1)]),
        value: String(value),
        onpick: (picked) => {
          [value] = MEATLESS.find(([key]) => String(key) === picked);
          title.textContent = `Bez masa: ${meatlessWord(value)}`;
        },
      }),
      h('small', {}, 'Bez masa znamená i\u00a0bez ryb, vývaru z\u00a0masa, sádla a\u00a0želatiny. Vývar, u\u00a0kterého nestojí zeleninový, se počítá jako masový.')),
  };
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
  const shown = (key, value) => (key === 'kids_eat' ? (value ? 'ano' : 'ne')
    : key === 'meatless' ? meatlessWord(value) : String(value ?? ''));
  const nameOf = (key) => (key === 'group' && newer.alike.length
    ? `stejná jako ${newer.alike.join(', ')}` : shown(key, newer[key]));
  const fields = [
    ['name', 'Název'], ['minutes', 'Doba vaření v\u00a0minutách'], ['servings', 'Počet porcí'],
    ['kids_eat', 'Jedí to i děti'], ['meatless', 'Bez masa'], ['ingredients', 'Suroviny'], ['steps', 'Postup'], ['group', 'Skupina'],
  ].filter(([key]) => shown(key, newer[key]) !== shown(key, typed[key]).trim());
  return [
    h('h2', {}, 'Recept mezitím upravil někdo jiný'),
    h('p', {}, fields.length
      ? 'Vaše úpravy zatím nejsou uložené, nahoře ale zůstaly. Níž je, v čem se liší to, co uložil někdo jiný. '
        + 'Co z toho chcete zachovat, přepište nahoru a dejte Uložit znovu.'
      : picture
        ? 'Text receptu se neliší, jen fotka.'
        : 'Uložil to samé co vy, takže není co doplnit. Stačí dát Uložit znovu.'),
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
      field('names', 'Názvy jídel', names, 'Každé na vlastní řádek. Suroviny a postup doplníte u jídla později.'),
      h('label', { class: 'check' }, kids, h('span', {}, 'Jedí je i děti')),
      h('div', { class: 'actions' },
        h('button', { class: 'primary' }, 'Přidat jídla'),
        h('a', { class: 'button', href: '#/jidla' }, 'Zrušit'))));
}
