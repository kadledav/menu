// The shopping list with changes the server does not know yet: node --test tests/web/

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { asText, completed, divided, isTooLong, linesOf, newlyBought, offers, sorted, tickOf } from '../../web/js/lines.js';

const WEEK = '2026-12-28';
const item = (name, more = {}) => ({
  key: name, name, quantity: null, department: 'pantry', need: { g: 100 }, days: ['2026-12-29'], meals: ['Guláš'],
  for_dinners: true, own: [], already: null, marks: [], at_home: false, bought: false, ...more,
});
const wish = (id, text) => ({ ids: [id], text, amounts: {} });
const ownItem = (name, id, more = {}) => item(name, {
  need: {}, days: [], meals: [], for_dinners: false, own: [wish(id, name)], ...more,
});
const page = (...items) => ({
  today: '2026-12-24', monday: WEEK, stamp: 5, items,
  departments: [
    { code: 'produce', title: 'Zelenina' }, { code: 'pantry', title: 'Trvanlivé' }, { code: 'other', title: 'Ostatní' },
  ],
  offered: [{ name: 'Kefír', department: 'produce' }, { name: 'granule', department: 'other' }],
});
const entry = (id, change, shown = null) => ({ id, change: { week: WEEK, ...change }, shown });
const names = (lines) => lines.map(({ name }) => name);
/** Names to buy and names in the basket. */
const split = (lines) => [names(lines.filter((line) => !line.bought)), names(lines.filter((line) => line.bought))];

test('a tick, and a tick taken back', () => {
  const now = page(item('rýže'), item('cukr'));
  const ticked = entry('t', tickOf(now.items[0], now), now.items[0]);
  assert.deepEqual(split(linesOf(now, [ticked])), [['cukr'], ['rýže']]);
  const back = entry('u', { kind: 'untick', key: 'rýže', marks: ['t'] });
  assert.deepEqual(split(linesOf(now, [ticked, back])), [['rýže', 'cukr'], []]);
  // Somebody else has it too, so it stays.
  const both = page(item('rýže', { bought: true, marks: ['other', 't'] }));
  assert.deepEqual(split(linesOf(both, [entry('u', { kind: 'untick', key: 'rýže', marks: ['x'] })])), [[], ['rýže']]);
});

test('both phones have it until both take it back', () => {
  const kept = page(item('rýže', { bought: true, marks: ['other'] }));
  const ticked = entry('t', tickOf(item('rýže'), kept), item('rýže'));
  const back = (...marks) => entry('u', { kind: 'untick', key: 'rýže', marks });
  assert.deepEqual(linesOf(kept, [ticked])[0].marks, ['other', 't']);
  assert.deepEqual(split(linesOf(kept, [ticked, back('t')])), [[], ['rýže']]);
  assert.deepEqual(split(linesOf(kept, [ticked, back('other', 't')])), [['rýže'], []]);
  // The kept page itself stays as the server sent it.
  assert.deepEqual(kept.items[0].marks, ['other']);
});

test('a wish changed into another thing leaves its line and is bought as that thing', () => {
  const now = page(item('mléko', { own: [wish('m', 'mléko 2 l')] }));
  const edited = entry('e', { kind: 'edit', ids: ['m'], text: 'žárovky' });
  const lines = linesOf(now, [edited]);
  assert.deepEqual(split(lines), [['mléko', 'žárovky'], []]);
  assert.deepEqual(lines[0].own, []);
  const change = tickOf(lines[1], now);
  assert.deepEqual([change.key, change.own], ['', [{ ids: ['m'], amounts: null, text: 'žárovky' }]]);
  assert.deepEqual(split(linesOf(now, [edited, entry('t', change, lines[1])])), [['mléko'], ['žárovky']]);
  // More of the same thing is still that line.
  const more = entry('e', { kind: 'edit', ids: ['m'], text: 'Mléko 3 l' });
  assert.equal(linesOf(now, [more]).length, 1);
});

test('what was ticked and is not on the list any more is still in the basket', () => {
  const before = page(item('rýže'));
  const ticked = entry('t', tickOf(before.items[0], before), before.items[0]);
  assert.deepEqual(split(linesOf(page(), [ticked])), [[], ['rýže']]);
  // The other phone bought it too: once is enough.
  assert.deepEqual(split(linesOf(page(item('rýže', { bought: true, marks: ['o'] })), [ticked])), [[], ['rýže']]);
});

test('a tick made in the list of another week', () => {
  const change = { ...tickOf(item('rýže'), page()), week: '2026-12-21' };
  assert.deepEqual(split(linesOf(page(item('rýže')), [entry('t', change)])), [['rýže'], []]);
  const own = ownItem('kefír', 'o');
  const ownChange = { ...tickOf(own, page()), week: '2026-12-21' };
  assert.deepEqual(split(linesOf(page(own), [entry('t', ownChange)])), [[], ['kefír']]);
});

test('own things without a connection: added, changed, moved, bought, removed', () => {
  const now = page(item('rýže'));
  const added = [entry('a', { kind: 'add', text: 'kefír 1 l' }), entry('b', { kind: 'add', text: 'žárovka' })];
  let lines = linesOf(now, added);
  assert.deepEqual(lines.map(({ name, department }) => [name, department]), [
    ['rýže', 'pantry'], ['kefír 1 l', 'produce'], ['žárovka', 'other'],
  ]);
  const more = [
    ...added,
    entry('c', { kind: 'edit', ids: ['a'], text: 'kefír 2 l' }),
    entry('d', { kind: 'place', key: '', own: 'b', department: 'pantry' }),
  ];
  lines = linesOf(now, more);
  assert.deepEqual(lines.slice(1).map(({ name, department }) => [name, department]), [
    ['kefír 2 l', 'produce'], ['žárovka', 'pantry'],
  ]);
  const ticked = entry('e', tickOf(lines[1], now), lines[1]);
  assert.deepEqual(split(linesOf(now, [...more, ticked])), [['rýže', 'žárovka'], ['kefír 2 l']]);
  assert.deepEqual(names(linesOf(now, [...more, entry('f', { kind: 'remove', ids: ['a'] })])), ['rýže', 'žárovka']);
});

test('removing what somebody added leaves what a dinner needs', () => {
  const now = page(item('mléko', { own: [wish('o', 'mléko 2 l')] }));
  const [line] = linesOf(now, [entry('r', { kind: 'remove', ids: ['o'] })]);
  assert.deepEqual([line.name, line.own], ['mléko', []]);
});

test('departments in the order of the shop, names in the Czech one', () => {
  const now = page(item('žito'), item('cizrna'), item('čočka'), item('chléb'), item('cibule', { department: 'produce' }),
    item('nic', { department: 'gone' }), item('sůl', { at_home: true }), item('ocet', { bought: true, marks: ['x'] }));
  const { departments, basket, home, left, bought } = sorted(now, linesOf(now, []));
  assert.deepEqual(departments.map(({ title, lines }) => [title, names(lines)]), [
    ['Zelenina', ['cibule']], ['Trvanlivé', ['cizrna', 'čočka', 'chléb', 'žito']], ['Ostatní', ['nic']],
  ]);
  assert.deepEqual([names(basket), names(home), left, bought], [['ocet'], ['sůl'], 6, 1]);
});

test('what was just ticked keeps its place until the finger is gone', () => {
  const now = page(item('cukr'), item('rýže'), item('sůl'));
  const before = linesOf(now, []);
  const after = linesOf(now, [entry('t', tickOf(before[1], now), before[1])]);
  const held = newlyBought(before, after);
  assert.deepEqual(names(held), ['rýže']);
  const shown = sorted(now, after, held);
  assert.deepEqual(shown.departments[0].lines.map(({ id, bought }) => [id, bought]), [
    ['cukr|buy', false], ['rýže|buy', true], ['sůl|buy', false],
  ]);
  assert.deepEqual([shown.basket.length, shown.left, shown.bought], [0, 2, 1]);
  assert.deepEqual(names(sorted(now, after).basket), ['rýže']);
  // Taken back meanwhile, it is there only once.
  assert.deepEqual(names(sorted(now, before, held).departments[0].lines), ['cukr', 'rýže', 'sůl']);
});

test('several things in one line', () => {
  assert.deepEqual(divided('mléko 1,5 l, chleba,rohlíky 10 ks;  pytle  do koše\nvejce'),
    ['mléko 1,5 l', 'chleba', 'rohlíky 10 ks', 'pytle do koše', 'vejce']);
  assert.deepEqual(divided('máslo,2 l mléko'), ['máslo', '2 l mléko']);
  assert.deepEqual(divided(' , '), []);
  assert.deepEqual(divided('jogurt (bílý, řecký), mléko'), ['jogurt (bílý, řecký)', 'mléko']);
  assert.deepEqual(divided('jogurt (bílý, mléko'), ['jogurt (bílý', 'mléko']);
});

test('a thing the server would not take', () => {
  assert.equal(isTooLong('ě'.repeat(80)), false);
  assert.equal(isTooLong('ě'.repeat(81)), true);
});

test('names are offered for what is being typed', () => {
  const now = page(ownItem('granule', 'g'));
  const lines = linesOf(now, []);
  assert.deepEqual(offers(now, lines, 'chleba, ke'), ['Kefír']);
  assert.deepEqual(offers(now, lines, 'gra'), []);
  assert.deepEqual(offers(now, lines, 'kefir'), []);
  assert.equal(completed('chleba, ke', 'Kefír'), 'chleba, Kefír');
  assert.equal(completed('ke', 'Kefír'), 'Kefír');
});

test('the list as a message', () => {
  const now = page(item('rýže', { quantity: '300 g' }), item('cibule', { department: 'produce' }), item('ocet', { bought: true }));
  assert.equal(asText(sorted(now, linesOf(now, []))), 'Zelenina\n- cibule\n\nTrvanlivé\n- rýže 300 g');
});
