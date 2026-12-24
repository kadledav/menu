// What the line under the field says: node --test tests/web/

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { statusText } from '../../web/js/status.js';

const says = (list, status) => statusText({ left: 0, bought: 0, ...list }, { problem: null, isSlow: false, waiting: 0, isSafe: true, ...status })
  .replaceAll('\u00a0', ' ');

test('without a connection it says that all is kept, not that something is to be done', () => {
  assert.equal(says({ left: 12 }, { problem: 'offline', waiting: 36 }), 'Zbývá 12 · bez spojení · uloženo v telefonu');
  assert.equal(says({ left: 12 }, { problem: 'offline' }), 'Zbývá 12 · bez spojení');
  assert.equal(says({ bought: 5 }, { problem: 'offline', waiting: 5 }), 'Vše v košíku · bez spojení · uloženo v telefonu');
  assert.equal(says({ left: 12 }, { problem: 'offline', waiting: 1, isSafe: false }), 'Zbývá 12 · bez spojení · nezavírejte aplikaci');
});

test('with a connection only slow sending is mentioned', () => {
  assert.equal(says({ left: 1 }, { waiting: 3 }), 'Zbývá 1');
  assert.equal(says({ left: 1 }, { waiting: 3, isSlow: true }), 'Zbývá 1 · odesílám…');
  assert.equal(says({ bought: 3 }, {}), 'Všechno je v košíku');
  assert.equal(says({}, {}), 'Nic nechybí');
});

test('a list for tonight only says so', () => {
  const tonight = (list, status) => statusText({ left: 0, bought: 0, ...list }, { problem: null, isSlow: false, waiting: 0, isSafe: true, ...status }, true)
    .replaceAll('\u00a0', ' ');
  assert.equal(tonight({ left: 4 }), 'Na dnešek 4');
  assert.equal(tonight({ bought: 4 }), 'Na dnešek vše');
  assert.equal(tonight({ bought: 4 }, { problem: 'offline', waiting: 4 }), 'Na dnešek vše · bez spojení · uloženo v telefonu');
});
