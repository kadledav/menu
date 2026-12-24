import assert from 'node:assert/strict';
import { test } from 'node:test';

import { atHome, daysAsObject, listed, onPortions, outOf, tied } from '../../web/js/format.js';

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

test('counts have the right form around them', () => {
  const plain = (text) => text.replaceAll('\u00a0', ' ');
  for (const [count, said] of [[1, 'na 1 porci'], [2.5, 'na 2,5 porce'], [4, 'na 4 porce'], [5, 'na 5 porcí']]) {
    assert.equal(plain(onPortions(count)), said);
  }
  for (const [home, all, said] of [
    [1, 1, 'Doma je 1 z 1 suroviny'], [1, 5, 'Doma je 1 z 5 surovin'], [3, 7, 'Doma jsou 3 ze 7 surovin'],
    [4, 10, 'Doma jsou 4 z 10 surovin'], [5, 12, 'Doma je 5 ze 12 surovin'], [8, 15, 'Doma je 8 z 15 surovin'],
  ]) assert.equal(plain(atHome(home, all)), said);
  const ze = Array.from({ length: 30 }, (_, index) => index + 1).filter((all) => outOf(1, all).includes(' ze'));
  assert.deepEqual(ze, [2, 3, 4, 6, 7, 12, 13, 14, 16, 17, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30]);
});
