// Photos of the meals: showing them, and making new ones small enough to send.

import { ApiError, LoginNeeded, putPhoto, remove } from './api.js';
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

/** The part of the meal form with the photo; `save` sends what was changed. */
export function photoField(meal) {
  // Undefined: as it was. Null: taken away. Otherwise the new pictures.
  let change;
  const error = h('p', { class: 'error', role: 'alert' });
  const picker = h('input', { type: 'file', accept: 'image/*', id: 'photo', 'aria-describedby': 'photo-hint', onchange: () => pick() });
  const body = h('div', { class: 'field' });

  const draw = (image, busy) => redraw(body,
    h('label', { for: 'photo' }, 'Fotka'),
    image,
    h('div', { class: 'actions' },
      h('label', { class: 'button' }, busy ? 'Připravuje se…' : image ? 'Vyměnit fotku' : 'Přidat fotku', picker),
      image && h('button', { type: 'button', onclick: drop }, 'Odebrat fotku')),
    error,
    h('small', { id: 'photo-hint' }, 'Vyfoť jídlo, nebo vyber fotku z galerie. Uloží se zmenšená a bez údajů o místě.'));

  const drop = () => {
    change = null;
    picker.value = '';
    error.textContent = '';
    draw(null);
  };

  const pick = async () => {
    const [file] = picker.files;
    if (!file) return;
    error.textContent = '';
    const before = body.querySelector('.photo');
    draw(before, true);
    try {
      const { canvas, ...pictures } = await shrink(file);
      change = pictures;
      canvas.className = 'photo';
      canvas.setAttribute('role', 'img');
      canvas.setAttribute('aria-label', 'Vybraná fotka');
      draw(canvas);
    } catch (problem) {
      if (!(problem instanceof ApiError)) throw problem;
      picker.value = '';
      error.textContent = problem.message;
      draw(before);
    }
  };

  const save = async (id) => {
    try {
      if (change) await putPhoto(id, change);
      else if (change === null) await remove(`/meals/${id}/photo`);
      change = undefined;
    } catch (problem) {
      if (!(problem instanceof ApiError) || problem instanceof LoginNeeded) throw problem;
      throw new ApiError(`Recept je uložený, ale fotka ne. ${problem.message}`);
    }
  };

  draw(photo(meal));
  return { element: body, save };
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
      ? 'Fotku ve formátu HEIC tenhle prohlížeč neumí otevřít. Ulož ji nejdřív jako JPEG, nebo ji přidej z telefonu, kterým je vyfocená.'
      : 'Tenhle soubor se nedá otevřít jako fotka. Zkus jinou, nejlépe JPEG.');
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
  throw new ApiError('Fotku se nepodařilo dost zmenšit. Zkus jinou.');
}
