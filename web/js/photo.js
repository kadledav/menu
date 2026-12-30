// Photos of the meals: showing them, and making new ones small enough to send.

import { ApiError, Conflict, LoginNeeded, putPhoto, removePhoto } from './api.js';
import { everyTap, h, icon, redraw } from './dom.js';

// Longest side in pixels and the most bytes the server takes.
const LARGE = { side: 1200, bytes: 600 * 1024 };
const SMALL = { side: 240, bytes: 40 * 1024 };

/** What is said when it is turned once more, by the quarters it is turned to the left. */
const TURNED = [
  'Fotka je zase tak, jak byla.',
  'Fotka je otočená o\u00a090 stupňů doleva.',
  'Fotka je otočená o\u00a0180 stupňů.',
  'Fotka je otočená o\u00a0270 stupňů doleva.',
];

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
  // What is on the screen: a picture as it came, and how many quarters it is turned to
  // the left. `wanted` is the same for what is being prepared.
  let settled;
  let wanted;
  // Only the last thing somebody did with the photo counts.
  let turn = 0;
  let preparing = null;
  const error = h('p', { class: 'error', role: 'alert' });
  const said = h('p', { class: 'visually-hidden', role: 'status' });
  const picker = h('input', { type: 'file', accept: 'image/*', id: 'photo', 'aria-describedby': 'photo-hint', onchange: () => pick() });
  const pickWord = h('span');
  const body = h('div', { class: 'field' });

  const draw = (image, busy) => {
    pickWord.textContent = busy ? 'Připravuje se…' : image ? 'Vyměnit fotku' : 'Přidat fotku';
    const before = body.querySelector('.photo');
    if (before && image) {
      // The buttons stay as they are, with the focus and a tap that is just happening.
      if (before !== image) before.replaceWith(image);
      return;
    }
    redraw(body,
      h('label', { for: 'photo' }, 'Fotka'),
      image,
      h('div', { class: 'actions' },
        h('label', { class: 'button' }, pickWord, picker),
        image && h('button', { type: 'button', 'aria-label': 'Otočit fotku doleva', onclick: everyTap(turnLeft) }, 'Otočit'),
        image && h('button', { type: 'button', onclick: () => reset(null) }, 'Odebrat fotku')),
      error,
      h('small', { id: 'photo-hint' }, 'Vyfoťte jídlo, nebo vyberte fotku z galerie. Uloží se zmenšená a bez údajů o místě.'));
  };

  const setChange = (wish) => {
    change = wish;
    markUnsaved();
  };

  const setBusy = (busy) => {
    body.setAttribute('aria-busy', String(busy));
    markUnsaved();
  };

  /** What is still being prepared is not saved either. */
  const markUnsaved = () => body.toggleAttribute('data-unsaved', change !== undefined || body.getAttribute('aria-busy') === 'true');

  /** Forgets what was picked or turned. Then there is the photo of `stored`, if it has one. */
  const reset = (wish, stored) => {
    turn += 1;
    preparing = null;
    const image = (stored && photo(stored)) || null;
    settled = { source: image && storedSource(image), quarters: 0 };
    wanted = settled;
    setChange(wish);
    setBusy(false);
    picker.value = '';
    error.textContent = '';
    said.textContent = '';
    draw(image);
  };

  const pick = () => {
    const [file] = picker.files;
    if (!file) return;
    wanted = { source: pickedSource(file), quarters: 0 };
    draw(body.querySelector('.photo'), true);
    preparing = prepare(wanted, ++turn);
  };

  /** The one being picked, when there is one, or else the one on the screen. */
  const turnLeft = () => {
    wanted = { source: wanted.source, quarters: (wanted.quarters + 1) % 4 };
    preparing = prepare(wanted, ++turn);
  };

  /** Resolves to the problem, if there was one. */
  const prepare = async ({ source, quarters }, mine) => {
    error.textContent = '';
    said.textContent = '';
    setBusy(true);
    let pictures;
    let problem;
    try {
      pictures = await turned(source, quarters, () => mine === turn);
    } catch (thrown) {
      if (!(thrown instanceof ApiError)) throw thrown;
      problem = thrown;
    } finally {
      if (mine === turn) {
        preparing = null;
        setBusy(false);
      }
    }
    if (mine !== turn) return null;
    if (problem) {
      wanted = settled;
      picker.value = '';
      error.textContent = problem.message;
      draw(body.querySelector('.photo'));
      return problem;
    }
    if (quarters || source === settled.source) said.textContent = TURNED[quarters];
    settled = wanted;
    setChange(pictures);
    draw(pictures ? pictures.canvas : source.untouched);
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
        // From now on what is stored may be this one, so turning back is a change too.
        if (sent) settled.source.untouched = null;
        shown = sent ? (await putPhoto(id, shown, sent)).photo : await removePhoto(id, shown);
        if (change === sent) setChange(undefined);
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
      reset(undefined, stored);
      return h('p', {}, shown ? 'Někdo změnil i fotku. Ta nová už je nahoře.' : 'Někdo odebral fotku.');
    }
    if (change) settled.source.untouched = null;
    const box = h('div', { class: 'field' },
      h('strong', {}, 'Fotka (uložil někdo jiný)'),
      shown ? photo(stored) : h('p', {}, 'Fotku někdo odebral.'),
      h('p', {}, change ? 'Když dáte Uložit znovu, bude platit ta vaše.' : 'Když dáte Uložit znovu, fotka se odebere.'),
      h('div', { class: 'actions' }, h('button', {
        type: 'button',
        onclick: () => {
          reset(undefined, stored);
          redraw(box, h('p', { tabindex: -1, 'data-autofocus': true }, shown ? 'Zůstane fotka, kterou uložil někdo jiný.' : 'Jídlo zůstane bez fotky.'));
        },
      }, shown ? 'Nechat tuhle fotku' : 'Nechat bez fotky')));
    return box;
  };

  reset(undefined, meal);
  return { element: h('div', {}, body, said), ready, save, newer };
}

/**
 * Where a photo is turned from: always the picture as it came, so that no number of taps
 * makes it worse. `canvas` resolves to it, decoded only once and only when it is needed.
 * `untouched` is the image of a stored photo, as long as nothing else was stored. It is
 * turned as it is on the screen: the server may have a newer one by now.
 */
const storedSource = (image) => ({
  untouched: image,
  canvas: onceDone(async () => {
    if (!image.complete || !image.naturalWidth) {
      throw new ApiError('Fotku se teď nepodařilo otočit, zkuste to prosím za chvíli znovu.');
    }
    return resized(image, LARGE.side);
  }),
});

const pickedSource = (file) => ({
  untouched: null,
  canvas: onceDone(async () => {
    try {
      return await decoded(file);
    } catch {
      const heic = /hei[cf]/i.test(`${file.type} ${file.name}`);
      throw new ApiError(heic
        ? 'Fotku ve formátu HEIC tenhle prohlížeč neumí otevřít. Uložte ji nejdřív jako JPEG, nebo ji přidejte z telefonu, kterým je vyfocená.'
        : 'Tenhle soubor se nedá otevřít jako fotka. Zkuste jinou, nejlépe JPEG.');
    }
  }),
});

/** `load` runs once for all who ask, and again only after it failed. */
function onceDone(load) {
  let loading = null;
  return () => {
    loading ??= load().catch((problem) => {
      loading = null;
      throw problem;
    });
    return loading;
  };
}

/** What is drawn on a canvas is already the way up the file says. */
async function decoded(file) {
  const image = await createImageBitmap(file);
  try {
    return resized(image, LARGE.side);
  } finally {
    image.close();
  }
}

/**
 * Both pictures as JPEG, or nothing when it is the stored photo as it was, or no longer
 * `isWanted`. Nothing but the picture is in them: no place, no time.
 */
async function turned(source, quarters, isWanted) {
  if (!quarters && source.untouched) return undefined;
  const original = await source.canvas();
  // Of quick taps only the last one is worth the work.
  if (!isWanted()) return undefined;
  const canvas = rotated(original, quarters);
  canvas.className = 'photo';
  canvas.setAttribute('role', 'img');
  canvas.setAttribute('aria-label', quarters ? 'Otočená fotka' : 'Vybraná fotka');
  // In two steps, so that fine detail does not turn into noise.
  const small = resized(resized(canvas, 2 * SMALL.side), SMALL.side);
  return { canvas, large: await jpeg(canvas, LARGE.bytes), small: await jpeg(small, SMALL.bytes) };
}

/** The same pixels, by quarters to the left. */
function rotated(source, quarters) {
  if (!quarters) return source;
  const { width, height } = source;
  const canvas = h('canvas', quarters % 2 ? { width: height, height: width } : { width, height });
  const context = canvas.getContext('2d');
  context.setTransform(...[null, [0, -1, 1, 0, 0, width], [-1, 0, 0, -1, width, height], [0, 1, -1, 0, height, 0]][quarters]);
  context.drawImage(source, 0, 0);
  return canvas;
}

function resized(image, side) {
  // The width of an image on the page is the one it is shown in.
  const [fullWidth, fullHeight] = [image.naturalWidth ?? image.width, image.naturalHeight ?? image.height];
  const scale = Math.min(1, side / Math.max(fullWidth, fullHeight));
  const width = Math.max(1, Math.round(fullWidth * scale));
  const height = Math.max(1, Math.round(fullHeight * scale));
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
