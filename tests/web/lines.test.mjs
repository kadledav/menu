// The shopping list with changes the server does not know yet: node --test tests/web/

import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  alwaysOf, asText, buyOf, completed, daysOf, divided, hadOf, isTooLong, leftForDinners, linesOf, newlyBought, offers, onlyTonight,
  putAwayOf, sorted, stillOf, tickOf,
} from '../../web/js/lines.js';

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

test('what the dinners of a week still need is counted with what waits in the phone', () => {
  const now = page(item('rýže'), item('cukr'), item('sůl', { at_home: true }), item('máslo', { bought: true, marks: ['m'] }),
    ownItem('granule', 'o1'));
  assert.equal(leftForDinners(linesOf(now, [])), 2);
  assert.equal(leftForDinners(linesOf(now, [entry('t', tickOf(now.items[0], now), now.items[0])])), 1);
});

test('a tick, and a tick taken back', () => {
  const now = page(item('rýže'), item('cukr'));
  assert.equal(tickOf(now.items[0], now).stamp, now.stamp, 'the server counts nothing twice');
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
  const garlic = page(item('česnek', { quantity: '15 stroužků' }));
  assert.match(asText(sorted(garlic, linesOf(garlic, []))), /- česnek 15 stroužků \(2\u00a0palice\)$/);
});

const TODAY = '2026-12-24';
/** What of a line is for tonight, with the rest for other days if there is some. */
const forTonight = (need, quantity, rest) => ({
  need, days: [TODAY], meals: ['Rizoto'], quantity, rest: rest ? { quantity: rest } : null,
});
const ofPage = (now, entries = []) => sorted(now, linesOf(now, entries));
const quantities = (lines) => lines.map(({ name, quantity }) => [name, quantity]);

test('what they have this time leaves the list and is not in the basket', () => {
  const now = page(item('máslo', { own: [wish('o', 'máslo 250 g')] }), ownItem('kefír', 'k'));
  const [butter, kefir] = now.items;
  const both = [entry('a', hadOf(butter, now), butter), entry('b', hadOf(kefir, now), kefir)];
  assert.deepEqual(both[0].change.meals, butter.meals);
  let shown = ofPage(now, both);
  assert.deepEqual([shown.left, shown.bought, names(shown.home)], [0, 0, ['máslo']]);
  // It does not stay under the finger: nobody ticked it.
  assert.deepEqual(newlyBought(linesOf(now, []), linesOf(now, both)), []);

  // The server knows it, then somebody takes it back without a connection.
  const later = page(item('máslo', { bought: true, had: true, marks: ['a'] }));
  const back = [
    entry('c', { kind: 'untick', key: 'máslo', marks: ['a'] }, { ...butter, isAlways: false }),
    entry('d', { kind: 'untick', key: 'kefír', marks: ['b'] }, { ...kefir, isAlways: false }),
  ];
  shown = ofPage(later, back);
  assert.deepEqual([shown.left, shown.home.length], [2, 0]);
  assert.equal(linesOf(later, back)[0].own.length, 1);
  // A page of the server that knows of it shows each once.
  assert.equal(ofPage(now, back).left, 2);
  // The other phone has it at home too.
  const shared = page(item('máslo', { bought: true, had: true, marks: ['a', 'x'] }));
  shown = ofPage(shared, back.slice(0, 1));
  assert.deepEqual([shown.left, shown.home.length], [0, 1]);
});

test('at home here and bought by the other phone is in the basket', () => {
  const now = page(item('rýže', { bought: true, had: true, marks: ['a'] }));
  const shown = ofPage(now, [entry('b', tickOf(item('rýže'), now), item('rýže'))]);
  assert.deepEqual([names(shown.basket), shown.home.length], [['rýže'], 0]);
  // Of what is partly in the basket the rest is at home.
  const rest = page(item('rýže', { bought: true, marks: ['a'] }), item('rýže', { already: { marks: ['a'], amounts: {}, dinners: 1 } }));
  const after = ofPage(rest, [entry('c', hadOf(rest.items[1], rest), rest.items[1])]);
  assert.deepEqual([after.left, after.bought, names(after.home)], [0, 1, ['rýže']]);
});

test('what they always have is at home, and back on the list when that is taken back', () => {
  const now = page(item('kmín', { own: [wish('o', 'kmín')] }));
  const [line] = now.items;
  const said = entry('a', alwaysOf(line), line);
  assert.deepEqual([ofPage(now, [said]).left, names(ofPage(now, [said]).home)], [0, ['kmín']]);
  const back = entry('b', { kind: 'untick', key: 'kmín', marks: ['a'] }, { ...line, isAlways: true });
  for (const [known, entries] of [[now, [said, back]], [page(item('kmín', { at_home: true })), [back]], [now, [back]]]) {
    const shown = ofPage(known, entries);
    assert.deepEqual([shown.left, shown.home.length], [1, 0]);
    assert.equal(shown.departments[0].lines[0].own.length, 1);
  }
});

test('only for tonight: the part of a line, and what was added by hand', () => {
  const now = page(
    item('rýže', { quantity: '500 g', tonight: forTonight({ g: 200 }, '200 g', '300 g') }),
    item('mrkev', { quantity: '1×', tonight: forTonight({ g: 100 }, '1×') }),
    item('brambory'),
    item('mléko', { own: [wish('m', 'mléko 2 l')], tonight: { ...forTonight({}, '2 l', '500 ml'), days: [], meals: [] } }),
    ownItem('kefír', 'k'),
    item('ocet', { bought: true, marks: ['x'] }), item('sůl', { at_home: true }),
  );
  const lines = linesOf(now, []);
  assert.deepEqual(daysOf(lines), { tonight: 2, later: 3 });
  const tonight = onlyTonight(lines);
  assert.deepEqual(quantities(tonight), [
    ['rýže', '200 g'], ['mrkev', '1×'], ['mléko', '2 l'], ['kefír', null], ['ocet', null], ['sůl', null],
  ]);

  // Ticked, the rest stays for another day and is on top of what is bought.
  const [rice, , milk] = tonight;
  assert.deepEqual([tickOf(rice, now).need, tickOf(rice, now).days], [{ g: 200 }, [TODAY]]);
  const ticks = [entry('a', tickOf(rice, now), rice), entry('b', tickOf(milk, now), milk)];
  const after = linesOf(now, ticks);
  const left = after.filter((line) => !line.bought && !line.at_home);
  assert.deepEqual(quantities(left), [
    ['rýže', '300 g'], ['mrkev', '1×'], ['brambory', null], ['mléko', '500 ml'], ['kefír', null],
  ]);
  assert.deepEqual(quantities(after.filter((line) => line.bought)), [['ocet', null], ['rýže', '200 g'], ['mléko', '2 l']]);
  assert.deepEqual(left[0].already, { marks: ['a'], amounts: { g: 200 }, dinners: 1 });
  assert.deepEqual([left[3].already, left[3].own], [null, []]);
  // In the list for tonight both rows stay a moment where they were.
  assert.deepEqual(names(newlyBought(tonight, onlyTonight(after))), ['rýže', 'mléko']);
  assert.deepEqual(daysOf(after), { tonight: 1, later: 3 });
  // Taken back it is for tonight again.
  const back = entry('c', { kind: 'untick', key: 'rýže', marks: ['a'] });
  const again = onlyTonight(linesOf(now, [ticks[0], back])).filter((line) => !line.bought);
  assert.ok(names(again).includes('rýže'));
});

test('a list kept by an older version of the page has no days to choose from', () => {
  assert.deepEqual(daysOf(linesOf(page(item('rýže'), ownItem('kefír', 'k')), [])), { tonight: 0, later: 1 });
});

test('a part taken back and bought again is no more than it was', () => {
  const need = { g: 300 };
  const days = ['2026-12-25', '2026-12-26', '2026-12-27'];
  const now = page(
    item('rýže', { quantity: '200 g', need, days, already: { marks: ['a'], amounts: { g: 100 }, dinners: 1 } }),
    item('rýže', { quantity: '100 g', need, days, bought: true, marks: ['a'] }),
  );
  const [, part] = linesOf(now, [entry('b', { kind: 'untick', key: 'rýže', marks: ['a'] })]);
  assert.deepEqual([part.quantity, part.need, part.days], ['100 g', { g: 100 }, ['2026-12-25']]);
});

test('food at home that ran out is to be bought, together with what is to be bought already', () => {
  const home = item('rýže', { at_home: true, quantity: '100 g', days: ['2026-12-28'] });
  const rest = item('rýže', { quantity: '200 g', need: { g: 200 } });
  const now = page(home, rest, item('cukr', { at_home: true }));
  const bought = entry('b', buyOf(home, now), home);
  assert.deepEqual(bought.change, { week: WEEK, kind: 'buy', key: 'rýže', stamp: 5 });
  const lines = linesOf(now, [bought]);
  assert.deepEqual(names(sorted(now, lines).home), ['cukr']);
  const [line] = lines.filter(({ name }) => name === 'rýže');
  assert.deepEqual([line.at_home, line.need, line.days, line.quantity], [false, { g: 300 }, ['2026-12-28', '2026-12-29'], '100 g + 200 g']);
  // What is bought again may be for a dinner of these days, so nothing says to wait with it.
  const later = page(home, { ...rest, too_early_for: ['2027-01-01'] });
  assert.deepEqual(linesOf(later, [bought]).find(({ name }) => name === 'rýže').too_early_for, []);
  // It can be ticked at once.
  assert.deepEqual(split(linesOf(now, [bought, entry('t', tickOf(line, now), line)])), [['cukr'], ['rýže']]);

  // Taken back, whether the server knew of it or not.
  const back = entry('u', { kind: 'untick', key: 'rýže', marks: ['b'] }, { ...home, rest, isHome: true });
  const told = page({ ...rest, need: { g: 300 } }, item('cukr', { at_home: true }));
  for (const shown of [linesOf(now, [bought, back]), linesOf(told, [back])]) {
    const states = shown.map(({ name, at_home: atHome, need }) => [name, atHome, need.g]);
    assert.deepEqual(states, [['cukr', true, 100], ['rýže', true, 100], ['rýže', false, 200]]);
  }
  // The other phone bought it meanwhile.
  const basket = page(item('rýže', { bought: true, marks: ['x'] }));
  assert.deepEqual(split(linesOf(basket, [back])), [[], ['rýže']]);
});

test('food that is still at home leaves the list and comes back', () => {
  const eggs = item('vejce', { quantity: '4×', maybe_home: true });
  const now = page(eggs, item('cukr'));
  const said = entry('s', stillOf(eggs), eggs);
  assert.deepEqual(said.change.days, ['2026-12-29']);
  const shown = sorted(now, linesOf(now, [said]));
  assert.deepEqual([shown.left, names(shown.home)], [1, ['vejce']]);
  const back = entry('u', { kind: 'untick', key: 'vejce', marks: ['s'] }, { ...eggs, isAlways: true });
  const told = page({ ...eggs, at_home: true }, item('cukr'));
  for (const lines of [linesOf(now, [said, back]), linesOf(told, [back])]) {
    assert.deepEqual([sorted(now, lines).left, sorted(now, lines).home], [2, []]);
  }
});

test('only what is in the basket goes home', () => {
  const lines = linesOf(page(item('rýže', { bought: true, marks: ['a'] }), item('cukr'), item('sůl', { bought: true, had: true }),
    ownItem('granule', 'o1', { bought: true })), []);
  assert.deepEqual(putAwayOf(lines), { keys: ['rýže'], own: ['o1'] });
});
