// Changes of the shopping that wait for the server: node --test tests/web/

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { queueIn } from '../../web/js/changes.js';
import { storageOf } from './storage.mjs';

let given = 0;
/** Names that do not come in order, as the real ones. */
const newId = () => `${(++given * 7919) % 1000}-${given}`;
const queue = (storage) => queueIn(storage, newId);

const add = (text) => ({ kind: 'add', text });
const tick = (key) => ({ kind: 'tick', key });
const untick = (...marks) => ({ kind: 'untick', key: 'mlek', marks });
const said = (one) => one.all().map(({ change }) => change.text ?? change.key ?? change.kind);

test('changes go in the order they were made, also after the app was closed', () => {
  const storage = storageOf();
  const first = queue(storage);
  for (const text of ['a', 'b', 'c']) first.add(add(text));
  const again = queue(storage);
  again.add(add('d'));
  assert.deepEqual(said(again), ['a', 'b', 'c', 'd']);
  assert.deepEqual(again.take(2).map(({ text }) => text), ['a', 'b']);
});

test('a clock set back changes nothing', (context) => {
  context.mock.timers.enable({ apis: ['Date'], now: 1_800_000_000_000 });
  const one = queue(storageOf());
  one.add(add('a'));
  context.mock.timers.setTime(1_000_000_000_000);
  one.add(add('b'));
  assert.deepEqual(said(one), ['a', 'b']);
});

test('what the server has is not sent again, the rest is', () => {
  const one = queue(storageOf());
  const [a, b] = [one.add(add('a')), one.add(add('b'))];
  assert.deepEqual(one.take(10).map(({ id }) => id), [a, b]);
  // The answer got lost: the same names go again.
  assert.deepEqual(one.take(10).map(({ id }) => id), [a, b]);
  one.settle([a]);
  assert.deepEqual(one.take(10).map(({ id }) => id), [b]);
});

test('what was not sent yet is taken back without telling anybody', () => {
  const one = queue(storageOf());
  const mark = one.add(tick('mlek'));
  assert.equal(one.add(untick(mark)), null);
  for (const kind of ['buy', 'still', 'always']) {
    assert.equal(one.add(untick(one.add({ kind, key: 'mlek' }))), null, kind);
    assert.deepEqual(one.all(), [], kind);
  }
  const thing = one.add(add('mléko'));
  assert.equal(one.add({ kind: 'edit', ids: [thing], text: 'mléko 2 l' }), null);
  assert.deepEqual(said(one), ['mléko 2 l']);
  assert.equal(one.add({ kind: 'remove', ids: [thing] }), null);
  assert.deepEqual(one.all(), []);
});

test('what the server may have is taken back by another change', () => {
  const storage = storageOf();
  const one = queue(storage);
  const mark = one.add(tick('mlek'));
  const thing = one.add(add('mléko'));
  one.take(10);
  // Also when the app was closed since.
  const again = queue(storage);
  again.add(untick(mark));
  again.add({ kind: 'edit', ids: [thing], text: 'mléko 2 l' });
  again.add({ kind: 'remove', ids: [thing] });
  assert.deepEqual(again.all().map(({ change }) => change.kind), ['tick', 'add', 'untick', 'edit', 'remove']);
});

test('of several ticks only the unsent ones are just dropped', () => {
  const one = queue(storageOf());
  const mark = one.add(tick('mlek'));
  one.add(untick('from another phone', mark));
  assert.deepEqual(one.all().map(({ change }) => change), [untick('from another phone')]);
});

test('two tabs add to one queue and lose nothing', () => {
  const storage = storageOf();
  const [one, other] = [queue(storage), queue(storage)];
  one.add(add('a'));
  other.add(add('b'));
  one.add(add('c'));
  assert.deepEqual(said(one), ['a', 'b', 'c']);
  assert.deepEqual(said(other), ['a', 'b', 'c']);
  // The one that waits for an answer learns that the other one was faster.
  const before = one.settled();
  other.settle(other.take(1).map(({ id }) => id));
  assert.notEqual(one.settled(), before);
  assert.deepEqual(said(one), ['b', 'c']);
});

test('a full storage: changes last as long as the page and it says so', () => {
  const storage = storageOf({ limit: 1 });
  const one = queue(storage);
  one.add(add('a'));
  assert.ok(one.isSafe());
  const b = one.add(add('b'));
  one.add(add('c'));
  assert.ok(!one.isSafe());
  assert.deepEqual(said(one), ['a', 'b', 'c']);
  const sent = one.take(10).map(({ id }) => id);
  one.add({ kind: 'remove', ids: [b] });
  assert.equal(one.all().length, 4);
  one.settle(sent);
  assert.deepEqual(said(one), ['remove']);
});

test('a storage that is forbidden, or gone in the middle', () => {
  const never = queue(storageOf({ isBroken: true }));
  never.add(add('a'));
  never.settle(never.take(1).map(({ id }) => id));
  assert.deepEqual(never.all(), []);
  assert.deepEqual(queueIn(undefined, newId).all(), []);

  const storage = storageOf();
  const one = queue(storage);
  one.add(add('a'));
  storage.isBroken = true;
  one.add(add('b'));
  assert.deepEqual(said(one), ['b']);
  storage.isBroken = false;
  assert.deepEqual(said(one), ['a', 'b']);
});

test('something unreadable does not hold up the rest', () => {
  const storage = storageOf();
  const one = queue(storage);
  one.add(add('a'));
  storage.kept.set('menu-change:x', '{"id":');
  storage.kept.set('menu-change:y', 'null');
  storage.kept.set('menu-walk', '{}');
  assert.deepEqual(said(one), ['a']);
  assert.ok(storage.kept.has('menu-walk'));
  one.drop();
  assert.deepEqual([...storage.kept.keys()], ['menu-walk']);
});

test('what they said they always have is taken back before it is told', () => {
  const one = queue(storageOf());
  const id = one.add({ kind: 'always', key: 'kmin', name: 'kmín', own: [] });
  assert.equal(one.add({ kind: 'untick', key: 'kmin', marks: [id] }), null);
  assert.deepEqual(one.all(), []);
});
