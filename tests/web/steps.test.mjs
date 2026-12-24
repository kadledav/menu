import assert from 'node:assert/strict';
import { test } from 'node:test';

import { stepsOf } from '../../web/js/steps.js';

test('every line is a step, without its number', () => {
  assert.deepEqual(stepsOf('1. Uvař těstoviny.\n\n2) Orestuj cibuli.\n- Smíchej.\n'), [
    'Uvař těstoviny.', 'Orestuj cibuli.', 'Smíchej.']);
  assert.deepEqual(stepsOf('Krok 1: Uvař.\n200 g mouky prosej.'), ['Uvař.', '200 g mouky prosej.']);
  assert.deepEqual(stepsOf('1.Umyjte brambory.\n2)Uvařte je.\n3 . Sceďte.'), ['Umyjte brambory.', 'Uvařte je.', 'Sceďte.']);
  assert.deepEqual(stepsOf('KROK 1\nUmyjte.\nKrok 2:\nUvařte.\n3.\nSceďte.'), ['Umyjte.', 'Uvařte.', 'Sceďte.']);
  assert.deepEqual(stepsOf('Krok 1 – 200 g mouky prosejte.\n2. krok: Zadělejte.'), ['200 g mouky prosejte.', 'Zadělejte.']);
  assert.deepEqual(stepsOf('Krok 1: 2 vejce rozšlehejte.\nKrok 2 (volitelně) osolte.\n3. krok\nPodávejte.'),
    ['2 vejce rozšlehejte.', 'Krok 2 (volitelně) osolte.', 'Podávejte.']);
  for (const line of ['Krok 3 zopakujte se zbylým těstem.', 'Krok 1–3 opakujte.', 'Krok 1 – 3 opakujte.', 'Krok 1.–3. opakujte.', 'Krok 2 a 3 opakujte.', 'Krok 12 zopakujte.']) {
    assert.deepEqual(stepsOf(line), [line]);
  }
  for (const line of ['1.5 l vody přiveďte k varu.', '2 vejce rozšlehejte.', '10 minut povařte.', 'Krokety osmažte.']) {
    assert.deepEqual(stepsOf(line), [line]);
  }
  assert.deepEqual(stepsOf(''), []);
  assert.deepEqual(stepsOf(null), []);
});

test('numbers inside of one line divide it only when they go one by one', () => {
  assert.deepEqual(stepsOf('1. Uvař rýži. 2. Přidej hrášek. 3. Podávej.'), ['Uvař rýži.', 'Přidej hrášek.', 'Podávej.']);
  assert.deepEqual(stepsOf('1.Uvař rýži. 2.Přidej hrášek.'), ['Uvař rýži.', 'Přidej hrášek.']);
  assert.deepEqual(stepsOf('Dej na 2. Polici zavři.'), ['Dej na 2. Polici zavři.']);
});

test('a title goes with what follows', () => {
  assert.deepEqual(stepsOf('Omáčka:\nSvař smetanu.\nTěsto: Zadělej.'), ['Omáčka: Svař smetanu.', 'Těsto: Zadělej.']);
});

test('one long paragraph is divided between sentences', () => {
  const text = 'Cibuli nakrájej nadrobno a na oleji ji nech zesklovatět. Přidej maso, např. Krůtí, a prudce ho opeč '
    + 'ze všech stran. Zalij vývarem, osol a duste přikryté 40 min. Potom přidej smetanu a nech ještě chvíli '
    + 'provařit. Podávej s rýží nebo s čerstvým chlebem!';
  const steps = stepsOf(text);
  assert.equal(steps.join(' '), text);
  assert.equal(steps.length, 2);
  assert.ok(steps.every((step) => step.length <= 140 && /[.!]$/.test(step)), steps.join('\n'));
  assert.ok(!steps.some((step) => step.startsWith('Krůtí')));
  // One that nobody can divide stays whole.
  assert.equal(stepsOf('a'.repeat(500)).length, 1);
});
