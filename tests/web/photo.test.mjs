// The photo in the form of a meal, above all turning it: node --test tests/web/

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { button } from './page.mjs';

// ── pictures of a few pixels, a letter each ──────────────────────────────

/** Rows of letters; a "file" of a picture is its rows as text. */
const PORTRAIT = 'AB\nCD\nEF';
const LEFT = 'BDF\nACE';
const DOWN = 'FE\nDC\nBA';
const RIGHT = 'ECA\nFDB';
const OTHER = 'XY\nZW';

let opened = 0;
const text = (canvas) => canvas.rows.map((row) => row.join('')).join('\n');

globalThis.createImageBitmap = async (file) => {
  const rows = (await file.text()).split('\n').map((row) => [...row]);
  if (rows[0].length < 2) throw new Error('This is not a picture.');
  opened += 1;
  return { rows, width: rows[0].length, height: rows.length, close: () => { opened -= 1; } };
};

/** What an image knows once it is loaded; before that it is not `complete`. */
const loaded = (letters) => {
  const rows = letters.split('\n').map((row) => [...row]);
  return { rows, complete: true, naturalWidth: rows[0].length, naturalHeight: rows.length };
};

/** As much of a canvas as copying and turning need. */
const createElement = document.createElement;
document.createElement = (tag) => {
  const element = createElement(tag);
  if (tag === 'img') return Object.assign(element, loaded(PORTRAIT));
  if (tag !== 'canvas') return element;
  const number = (name) => Number(element.getAttribute(name));
  Object.defineProperties(element, { width: { get: () => number('width') }, height: { get: () => number('height') } });
  let [a, b, c, d, e, f] = [1, 0, 0, 1, 0, 0];
  element.getContext = () => ({
    fillRect: () => {},
    setTransform: (...matrix) => { [a, b, c, d, e, f] = matrix; },
    drawImage: (image) => {
      element.rows = Array.from({ length: element.height }, () => Array(element.width).fill('.'));
      image.rows.forEach((row, y) => row.forEach((pixel, x) => {
        const [middleX, middleY] = [x + 0.5, y + 0.5];
        element.rows[Math.floor(b * middleX + d * middleY + f)][Math.floor(a * middleX + c * middleY + e)] = pixel;
      }));
    },
  });
  element.toBlob = (done) => setTimeout(() => done(new Blob([text(element)])));
  return element;
};

// ── the server and the form ──────────────────────────────────────────────

const { photoField } = await import('../../web/js/photo.js');
const { Conflict } = await import('../../web/js/api.js');
const { hasUnsavedInput } = await import('../../web/js/dom.js');

const MEAL = { id: 7, name: 'Guláš', photo: 'v1' };

/** The form of a meal, and what it asks the server for; `answer` may stand in for it. */
function form({ meal = MEAL, answer = () => {} } = {}) {
  const asked = [];
  let version = 1;
  globalThis.fetch = async (path, { method = 'GET', body } = {}) => {
    const sent = body && await body.text();
    asked.push([method, path, ...(sent ? [sent] : [])]);
    const own = await answer(method, asked);
    if (own) return own;
    // By now the other phone may have saved another one.
    if (method === 'GET') return new Response(OTHER, { headers: { 'Content-Type': 'image/jpeg' } });
    return Response.json({ photo: `v${version += 1}` }, { headers: { 'Menu-Version': 'test' } });
  };
  const field = photoField(meal);
  const picker = field.element.all.find((element) => element.getAttribute('type') === 'file');
  const shown = () => field.element.querySelector('.photo');
  return {
    ...field,
    asked,
    shown,
    letters: () => text(shown()),
    turn: () => button(field.element, 'Otočit').tap(),
    pick: (letters) => {
      picker.files = [new File([letters], 'plate.jpg')];
      picker.listeners.change();
    },
    problem: () => field.element.all.find((element) => element.getAttribute('role') === 'alert').textContent,
    says: () => field.element.all.find((element) => element.getAttribute('role') === 'status').textContent.replaceAll('\u00a0', ' '),
    isUnsaved: () => {
      document.querySelectorAll = (selector) => (selector.startsWith('form') ? [field.element] : []);
      return hasUnsavedInput();
    },
  };
}

const PUT = (shown, letters) => ['PUT', `/api/meals/7/photo?shown=${shown}&thumb=${letters.length}`, letters + letters];

test('a tap turns the stored photo to the left, four give it back', async () => {
  const { element, asked, shown, letters, turn, ready, save, says, isUnsaved } = form();
  const stored = shown();
  const buttons = ['Otočit', 'Odebrat fotku'].map((word) => button(element, word));
  assert.equal(isUnsaved(), false);
  for (const [wanted, words] of [[LEFT, '90 stupňů doleva'], [DOWN, '180 stupňů'], [RIGHT, '270 stupňů doleva']]) {
    await turn();
    await ready();
    assert.equal(letters(), wanted);
    assert.equal(says(), `Fotka je otočená o ${words}.`);
    assert.equal(isUnsaved(), true);
  }
  await turn();
  await ready();
  assert.equal(shown(), stored);
  assert.equal(says(), 'Fotka je zase tak, jak byla.');
  assert.equal(isUnsaved(), false);
  // The buttons were never drawn again, so the focus and the next tap stay on them.
  assert.deepEqual(['Otočit', 'Odebrat fotku'].map((word) => button(element, word)), buttons);
  await save(7);
  // Nothing was saved, and nothing loaded again either: it works without a connection.
  assert.deepEqual(asked, []);
});

test('a turned photo is saved over the version that was shown, both sizes', async () => {
  const { asked, turn, save, isUnsaved } = form();
  await turn();
  // It is still being turned.
  await save(7);
  assert.deepEqual(asked, [PUT('v1', LEFT)]);
  assert.equal(isUnsaved(), false);
});

test('a photo that is still being turned is not saved yet', async () => {
  const { turn, ready, isUnsaved } = form();
  await turn();
  assert.equal(isUnsaved(), true);
  await Promise.all([turn(), turn(), turn()]);
  await ready();
  assert.equal(isUnsaved(), false);
});

test('the photo on the screen is turned, not a newer one of the server', async () => {
  const { turn, letters, ready, save } = form({
    answer: (method) => method === 'PUT'
      && Response.json({ message: 'Mezitím ji někdo změnil.' }, { status: 409, headers: { 'Menu-Version': 'test' } }),
  });
  await turn();
  await ready();
  assert.equal(letters(), LEFT);
  await assert.rejects(save(7), Conflict);
});

test('of quick taps each one counts', async () => {
  const { asked, turn, letters, save } = form();
  await Promise.all([turn(), turn(), turn()]);
  await save(7);
  assert.equal(letters(), RIGHT);
  assert.deepEqual(asked, [PUT('v1', RIGHT)]);
});

test('a photo picked or taken away while another one is turning wins', async () => {
  const picked = form();
  await picked.turn();
  picked.pick(OTHER);
  await picked.save(7);
  assert.equal(picked.letters(), OTHER);
  assert.deepEqual(picked.asked, [PUT('v1', OTHER)]);

  const removed = form();
  await removed.turn();
  await button(removed.element, 'Odebrat fotku').tap();
  await removed.save(7);
  assert.equal(removed.shown(), null);
  assert.equal(button(removed.element, 'Otočit'), undefined);
  assert.deepEqual(removed.asked, [['DELETE', '/api/meals/7/photo?shown=v1']]);
});

test('a picked photo is turned too, even while it is being prepared', async () => {
  const { asked, pick, turn, letters, ready, save } = form();
  pick(OTHER);
  await turn();
  await ready();
  assert.equal(letters(), 'YW\nXZ');
  for (let taps = 0; taps < 3; taps += 1) await turn();
  await save(7);
  assert.equal(letters(), OTHER);
  // The picked one is new even when it is not turned.
  assert.deepEqual(asked, [PUT('v1', OTHER)]);
  assert.equal(opened, 0);
});

test('a photo that did not load stays as it was, and the next tap tries again', async () => {
  const { shown, turn, letters, ready, problem, says, isUnsaved } = form();
  const stored = shown();
  // Broken, so it has no size.
  stored.naturalWidth = 0;
  await turn();
  await assert.rejects(ready());
  assert.equal(problem(), 'Fotku se teď nepodařilo otočit, zkuste to prosím za chvíli znovu.');
  assert.equal(says(), '');
  assert.equal(shown(), stored);
  assert.equal(isUnsaved(), false);
  stored.naturalWidth = 2;
  await turn();
  await ready();
  assert.equal(problem(), '');
  assert.equal(letters(), LEFT);
});

test('a bad file leaves the turned photo there', async () => {
  const { asked, pick, turn, letters, ready, problem, save } = form();
  await turn();
  await ready();
  pick('?');
  await assert.rejects(ready());
  assert.match(problem(), /nedá otevřít/);
  await turn();
  await save(7);
  assert.equal(letters(), DOWN);
  assert.deepEqual(asked, [PUT('v1', DOWN)]);
});

test('turned back while it is being saved, it is saved once more', async () => {
  const taps = [];
  const { asked, turn, save } = form({
    answer: (method) => {
      if (method === 'PUT' && !taps.length) for (let count = 0; count < 3; count += 1) taps.push(turn());
    },
  });
  await turn();
  await save(7);
  assert.deepEqual(asked, [PUT('v1', LEFT), PUT('v2', PORTRAIT)]);
});

test('what somebody else saved meanwhile can be kept and turned', async () => {
  let isTaken = true;
  const { element, asked, turn, shown, save, newer } = form({
    answer: (method) => method === 'PUT' && isTaken
      && Response.json({ message: 'Mezitím ji někdo změnil.' }, { status: 409, headers: { 'Menu-Version': 'test' } }),
  });
  await turn();
  await assert.rejects(save(7), Conflict);
  isTaken = false;
  const box = newer({ ...MEAL, photo: 'v5' });
  await button(box, 'Nechat tuhle fotku').tap();
  assert.equal(shown().getAttribute('src'), '/api/meals/7/photo/v5');
  assert.ok(button(element, 'Otočit'));
  await turn();
  await save(7);
  assert.deepEqual(asked.slice(1), [PUT('v5', LEFT)]);
});
