import assert from 'node:assert/strict';
import { test } from 'node:test';

import { alsoOn, daysAsObject, fewNames, foodFor, foodTaken, fromDay, listed, onDays, onPortions, outOf, portions, saidFor, tied } from '../../web/js/format.js';

const plain = (text) => text.replaceAll('\u00a0', ' ');

test('one-letter words and numbers with a unit stay together on a line', () => {
  for (const [text, shown] of [
    ['Kuře s rýží', 'Kuře s~rýží'],
    ['Pečte 20 minut při 170 °C.', 'Pečte 20~minut při 170~°C.'],
    ['Vařte 20 až 30 min.', 'Vařte 20 až 30~min.'],
    ['Přidejte 1 1/2 hrnku vody a 2 PL oleje.', 'Přidejte 1~1/2~hrnku vody a~2~PL oleje.'],
    ['Duste 2 a půl hodiny.', 'Duste 2 a~půl~hodiny.'],
    ['Duste ½ hodiny, 50 % vody', 'Duste ½~hodiny, 50~% vody'],
    ['Rozdělte na 4 hladké a 2 lístky', 'Rozdělte na 4 hladké a~2 lístky'],
  ]) assert.equal(tied(text), shown.replaceAll('~', '\u00a0'), text);
});

test('days are named as they are said', () => {
  assert.equal(daysAsObject(['2027-01-09']), 'sobotu');
  assert.equal(daysAsObject(['2027-01-09', '2027-01-10']), 'sobotu a\u00a0neděli');
  assert.equal(daysAsObject(['2027-01-04', '2027-01-06', '2027-01-08']), 'pondělí, středu a\u00a0pátek');
  assert.equal(listed([]), '');
});

test('days that are not near have their dates', () => {
  const said = (days) => onDays(days, '2026-12-31').replaceAll('\u00a0', ' ');
  assert.equal(said(['2027-01-05']), 'na úterý');
  assert.equal(said(['2027-01-05', '2027-01-06']), 'na úterý a středu');
  assert.equal(said(['2027-01-05', '2027-01-08']), 'na úterý 5. 1. a pátek 8. 1.');
});

test('counts have the right form around them', () => {
  for (const [count, said] of [[1, 'na 1 porci'], [2.5, 'na 2,5 porce'], [4, 'na 4 porce'], [5, 'na 5 porcí']]) {
    assert.equal(plain(onPortions(count)), said);
  }
  assert.deepEqual([1, 3, 6].map((count) => plain(saidFor(count))), ['asi na 1 večeři', 'asi na 3 večeře', 'asi na 6 večeří']);
  const ze = Array.from({ length: 30 }, (_, index) => index + 1).filter((all) => outOf(1, all).includes(' ze'));
  assert.deepEqual(ze, [2, 3, 4, 6, 7, 12, 13, 14, 16, 17, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30]);
});

test('an offer names what is missing', () => {
  const says = (all, missing, most) => {
    const said = foodFor({ ingredients: all, missing }, most);
    return said && plain(said);
  };
  assert.equal(says(3, []), 'Všechno je doma');
  assert.equal(says(4, ['smetana']), 'Chybí: smetana');
  assert.equal(says(8, ['smetana', 'kopr', 'houby', 'brambory']), 'Chybí: smetana, kopr, houby, brambory');
  assert.equal(says(6, ['a', 'b', 'c', 'd', 'e', 'f']), 'Chybí: a, b, c a 3 další');
  assert.equal(says(6, ['a', 'b', 'c', 'd', 'e', 'f'], 2), 'Chybí: a, b a 4 další');
  // No ingredients are known.
  assert.equal(says(0, []), null);
});

test('an offer says which later dinner would lack its food', () => {
  const rice = { name: 'rýže', date: '2027-01-08' };
  assert.equal(foodTaken(), null);
  assert.equal(plain(foodTaken([rice])), 'Pak chybí: rýže na pátek');
  const more = [rice, { name: 'losos', date: '2027-01-06' }, { name: 'kopr', date: '2027-01-06' }];
  assert.equal(plain(foodTaken(more, 1)), 'Pak chybí: rýže na pátek a 2 další');
  assert.equal(plain(foodTaken([more[1], { ...rice, name: 'losos' }])), 'Pak chybí: losos na středu a pátek');
  // The planned dinner of tonight goes nobody knows where yet.
  assert.equal(plain(foodTaken([{ name: 'hovězí maso', date: null }, rice])), 'Pak chybí: hovězí maso, rýže na pátek');
  assert.equal(plain(foodTaken([{ name: 'rýže', date: null }, rice])), 'Pak chybí: rýže');
});

test('a name takes no more room than the number of the others', () => {
  assert.equal(plain(fewNames(['a', 'b', 'c'], 2)), 'a, b, c');
  assert.equal(plain(fewNames(['a', 'b', 'c', 'd'], 2)), 'a, b a 2 další');
});

test('what is left from a day, and what is cooked for one', () => {
  const week = ['2026-12-21', '2026-12-22', '2026-12-23', '2026-12-24', '2026-12-25', '2026-12-26', '2026-12-27'];
  assert.deepEqual(week.map((day) => fromDay(day).replace('\u00a0', ' ')),
    ['z pondělí', 'z úterý', 'ze středy', 'ze čtvrtka', 'z pátku', 'ze soboty', 'z neděle']);
  assert.equal(alsoOn(week[2]).replaceAll('\u00a0', ' '), 'i na středu');
});

test('a number of portions stays on one line', () => {
  assert.deepEqual([1, 3, 6, 2.5].map(portions), ['1\u00a0porce', '3\u00a0porce', '6\u00a0porcí', '2,5\u00a0porce']);
});
