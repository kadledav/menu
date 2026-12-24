// Photos of the meals: showing them, and making new ones small enough to send.

import { ApiError, Conflict, LoginNeeded, putPhoto, removePhoto } from './api.js';
import { h, icon, redraw } from './dom.js';

// Longest side in pixels and the most bytes the server takes.
const LARGE = { side: 1200, bytes: 600 * 1024 };
const SMALL = { side: 240, bytes: 40 * 1024 };

/** The photo of a meal in full width, or nothing when it has none. */
export const photo = (meal) => meal.photo && h('img', {
  class: 'photo', width: 1200, height: 900, alt: `Fotka jídla ${meal.name}`,
  src: `/api/meals/${meal.id}/photo/${meal.photo}`,
});

/** A small photo for a list, or an empty plate. The name stands next to it. */
export const thumb = (meal) => (meal.photo
  ? h('img', {
    class: 'thumb', loading: 'lazy', decoding: 'async', width: 56, height: 56, alt: '',
    src: `/api/meals/${meal.id}/thumb/${meal.photo}`,
  })
  : h('span', { class: 'thumb' }, icon('tonight')));

/**
 * The part of the meal form with the photo. `ready` waits for a photo that is
 * still being prepared, `save` sends what was changed, and `newer` takes over
 * the photo somebody else saved meanwhile.
 */
export function photoField(meal) {
  // Undefined: as it was. Null: taken away. Otherwise the new pictures.
  let change;
  // The stored version the change is made from.
  let shown = meal.photo;
  // Only the last picked photo counts.
  let turn = 0;
  let preparing = null;
  const error = h('p', { class: 'error', role: 'alert' });
  const picker = h('input', { type: 'file', accept: 'image/*', id: 'photo', 'aria-describedby': 'photo-hint', onchange: () => pick() });
  const body = h('div', { class: 'field' });

  const draw = (image, busy) => redraw(body,
    h('label', { for: 'photo' }, 'Fotka'),
    image,
    h('div', { class: 'actions' },
      h('label', { class: 'button' }, busy ? 'Připravuje se…' : image ? 'Vyměnit fotku' : 'Přidat fotku', picker),
      image && h('button', { type: 'button', onclick: () => reset(null) }, 'Odebrat fotku')),
    error,
    h('small', { id: 'photo-hint' }, 'Vyfoťte jídlo, nebo vyberte fotku z galerie. Uloží se zmenšená a bez údajů o místě.'));

  /** Forgets what was picked. */
  const reset = (wanted, image) => {
    turn += 1;
    preparing = null;
    change = wanted;
    picker.value = '';
    error.textContent = '';
    draw(image);
  };

  const pick = () => {
    const [file] = picker.files;
    if (file) preparing = prepare(file, ++turn);
  };

  /** Resolves to the problem, if there was one. */
  const prepare = async (file, mine) => {
    error.textContent = '';
    const before = body.querySelector('.photo');
    draw(before, true);
    let pictures;
    let problem;
    try {
      pictures = await shrink(file);
    } catch (thrown) {
      if (!(thrown instanceof ApiError)) throw thrown;
      problem = thrown;
    } finally {
      if (mine === turn) preparing = null;
    }
    if (mine !== turn) return null;
    if (problem) {
      picker.value = '';
      error.textContent = problem.message;
      draw(before);
      return problem;
    }
    const { canvas } = pictures;
    change = pictures;
    canvas.className = 'photo';
    canvas.setAttribute('role', 'img');
    canvas.setAttribute('aria-label', 'Vybraná fotka');
    draw(canvas);
    return null;
  };

  const ready = async () => {
    let problem = null;
    while (preparing) problem = await preparing;
    if (problem) throw problem;
  };

  const save = async (id) => {
    try {
      // One may have been picked while the recipe was on its way.
      await ready();
      // Another photo may be picked while this one is on its way.
      while (change !== undefined) {
        const sent = change;
        shown = sent ? (await putPhoto(id, shown, sent)).photo : await removePhoto(id, shown);
        if (change === sent) change = undefined;
        await ready();
      }
    } catch (problem) {
      if (!(problem instanceof ApiError) || problem instanceof LoginNeeded || problem instanceof Conflict) throw problem;
      throw new ApiError(`Recept je uložený, ale fotka ne. ${problem.message}`);
    }
  };

  /** What to show about it, or null when it is not another one. */
  const newer = (stored) => {
    if ((stored.photo ?? null) === (shown ?? null)) return null;
    shown = stored.photo;
    const mine = change || (change === null && shown);
    if (!mine) {
      reset(undefined, photo(stored));
      return h('p', {}, shown ? 'Někdo změnil i fotku. Ta nová už je nahoře.' : 'Někdo odebral fotku.');
    }
    const box = h('div', { class: 'field' },
      h('strong', {}, 'Fotka (uložil někdo jiný)'),
      shown ? photo(stored) : h('p', {}, 'Fotku někdo odebral.'),
      h('p', {}, change ? 'Když dáte Uložit znovu, bude platit ta vaše.' : 'Když dáte Uložit znovu, fotka se odebere.'),
      h('div', { class: 'actions' }, h('button', {
        type: 'button',
        onclick: () => {
          reset(undefined, photo(stored));
          redraw(box, h('p', { tabindex: -1, 'data-autofocus': true }, shown ? 'Zůstane fotka, kterou uložil někdo jiný.' : 'Jídlo zůstane bez fotky.'));
        },
      }, shown ? 'Nechat tuhle fotku' : 'Nechat bez fotky')));
    return box;
  };

  draw(photo(meal));
  return { element: body, ready, save, newer };
}

/**
 * Both pictures as JPEG. What is drawn on a canvas is already turned the right
 * way up, and nothing but the picture leaves it: no place, no time.
 */
async function shrink(file) {
  let image;
  try {
    image = await createImageBitmap(file);
  } catch {
    const heic = /hei[cf]/i.test(`${file.type} ${file.name}`);
    throw new ApiError(heic
      ? 'Fotku ve formátu HEIC tenhle prohlížeč neumí otevřít. Uložte ji nejdřív jako JPEG, nebo ji přidejte z telefonu, kterým je vyfocená.'
      : 'Tenhle soubor se nedá otevřít jako fotka. Zkuste jinou, nejlépe JPEG.');
  }
  const canvas = resized(image, LARGE.side);
  image.close();
  // In two steps, so that fine detail does not turn into noise.
  const small = resized(resized(canvas, 2 * SMALL.side), SMALL.side);
  return { canvas, large: await jpeg(canvas, LARGE.bytes), small: await jpeg(small, SMALL.bytes) };
}

function resized(image, side) {
  const scale = Math.min(1, side / Math.max(image.width, image.height));
  const width = Math.max(1, Math.round(image.width * scale));
  const height = Math.max(1, Math.round(image.height * scale));
  const canvas = h('canvas', { width, height });
  const context = canvas.getContext('2d');
  // JPEG has no transparency; without this it would turn black.
  context.fillStyle = 'white';
  context.fillRect(0, 0, width, height);
  context.imageSmoothingQuality = 'high';
  context.drawImage(image, 0, 0, width, height);
  return canvas;
}

async function jpeg(canvas, bytes) {
  for (const quality of [0.82, 0.7, 0.55, 0.4]) {
    const blob = await new Promise((resolve) => { canvas.toBlob(resolve, 'image/jpeg', quality); });
    if (blob && blob.size <= bytes) return blob;
  }
  throw new ApiError('Fotku se nepodařilo dost zmenšit. Zkuste jinou.');
}
