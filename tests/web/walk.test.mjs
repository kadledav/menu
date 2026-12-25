// The planning of a week when the plan changes under it: node --test tests/web/

import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  agreed, ending, isClash, isOfferValid, losesDinner, newWalk, question, review, whatChanged, withChange, withDay, withOpened,
  withOurs, withRefused, withTheirs, withoutRefused,
} from '../../web/js/walk.js';

const DAYS = ['2027-01-04', '2027-01-05', '2027-01-06'];
const SOUP = { id: 1, name: 'Polévka' };
const RICE = { id: 2, name: 'Rizoto' };
const STEW = { id: 3, name: 'Guláš' };

/** The day `at` in the plan. */
const planned = (at, { who = 'two', meal = null, revision = 0 } = {}) => ({ date: DAYS[at], who, meal, revision });

/** A walk through days of which nothing is planned yet. */
const walkOf = (...days) => newWalk({
  monday: DAYS[0], days: days.map((day) => ({ day, who: 'two' })), options: { new_dishes: false },
});
const take = (walk, at, meal) => ({ ...withChange({ ...walk, at }, { state: 'meal', offer: { meal } }), at: walk.at });

/** What a review of the walk says when the plan is `now`. */
async function reviewed(walk, now, { gone = [], past = [] } = {}) {
  globalThis.fetch = async (path, { body }) => {
    assert.equal(path, '/api/planning/review');
    const answer = JSON.parse(body).days.map(({ date, meal_id: id }) => ({
      now: now.find((day) => day.date === date),
      past: past.includes(date),
      meal: [SOUP, RICE, STEW].find((meal) => meal.id === id && !gone.includes(meal)) ?? null,
    }));
    return Response.json(answer, { headers: { 'Menu-Version': '1' } });
  };
  return review(walk);
}

test('a week saved on the other phone is not overwritten after a reload', async () => {
  const plan = [planned(0, { meal: RICE, revision: 1 }), planned(1, { who: 'nobody', revision: 1 }), planned(2)];
  const found = await reviewed(walkOf(planned(0), planned(1), planned(2)), plan);
  assert.deepEqual(found.taken, [DAYS[0], DAYS[1]]);
  assert.match(whatChanged(found), /^Na druhém telefonu mezitím někdo naplánoval pondělí a\súterý\. Co platí, vyberete na konci\.$/);
  assert.equal(found.isSaved, true, 'nothing was decided here');

  // The days are decided after that, and only then it matters whose they are.
  let walk = take(found.walk, 0, SOUP);
  assert.deepEqual(walk.days.map(isClash), [true, false, false]);
  assert.equal(agreed(walk)[0].revision, 1);
  // Another reload keeps the clash, without telling it again.
  const again = await reviewed(walk, plan);
  assert.deepEqual(again.taken, []);
  assert.deepEqual(again.walk.days.map(isClash), [true, false, false]);
  assert.equal(again.walk.days[0].revision, 0);
  walk = withOurs(again.walk, DAYS[0]);
  assert.deepEqual(walk.days.map(isClash), [false, false, false]);
  assert.deepEqual(agreed(walk), [{ date: DAYS[0], who: 'two', meal_id: SOUP.id, revision: 1 }]);
});

test('a decided day that somebody changed waits for a decision', async () => {
  const walk = take(take(walkOf(planned(0), planned(1)), 0, SOUP), 1, RICE);
  const { walk: next, isSaved } = await reviewed(walk, [planned(0, { meal: STEW, revision: 4 }), planned(1)]);
  assert.equal(isSaved, false);
  assert.deepEqual(next.days.map(isClash), [true, false]);
  assert.equal(next.days[1].revision, 0);
});

test('a change that agrees with us or leaves the day empty is taken over', async () => {
  let walk = take(walkOf(planned(0), planned(1), planned(2)), 0, SOUP);
  walk = withChange({ ...walk, at: 1 }, { state: 'nobody' });
  const plan = [
    planned(0, { meal: SOUP, revision: 1 }), planned(1, { who: 'nobody', revision: 1 }), planned(2, { revision: 2 }),
  ];
  const { walk: next, isSaved, taken } = await reviewed(walk, plan);
  assert.equal(isSaved, true);
  assert.deepEqual(taken, []);
  assert.deepEqual(next.days.map((day) => day.revision), [1, 1, 2]);
  assert.ok(next.days.every((day) => day.theirs === null));
});

test('a day decided the same way as theirs is nothing to settle', async () => {
  const { walk } = await reviewed(walkOf(planned(0)), [planned(0, { meal: SOUP, revision: 3 })]);
  const same = take(walk, 0, SOUP);
  assert.equal(isClash(same.days[0]), false);
  assert.equal(agreed(same)[0].revision, 3);
});

test('a day left as it is stays whatever it becomes', async () => {
  const walk = withChange(walkOf(planned(0)), { state: 'left' });
  const { walk: next, taken } = await reviewed(walk, [planned(0, { meal: SOUP, revision: 1 })]);
  assert.deepEqual(taken, []);
  assert.equal(next.days[0].theirs, null);
  assert.deepEqual(agreed(next), []);
});

test('a week left to the other phone ends with nothing to save', async () => {
  const walk = { ...take(take(walkOf(planned(0), planned(1)), 0, SOUP), 1, RICE), at: null };
  assert.equal(ending(walk), 'save');
  const plan = [planned(0, { meal: STEW, revision: 1 }), planned(1, { who: 'nobody', revision: 1 })];
  let { walk: next } = await reviewed(walk, plan);
  assert.equal(ending(next), 'unsettled');
  next = withTheirs(next, DAYS[0]).walk;
  assert.equal(ending(next), 'unsettled');
  assert.equal(ending(withOurs(next, DAYS[1])), 'save');
  next = withTheirs(next, DAYS[1]).walk;
  assert.equal(ending(next), 'nothing');
  assert.deepEqual(agreed(next), []);
});

test('a walk that left every day as it is ends with nothing to save', () => {
  let walk = walkOf(planned(0, { meal: SOUP, revision: 1 }), planned(1));
  walk = withChange(walk, { state: 'left' });
  walk = withChange({ ...walk, at: 1 }, { state: 'left' });
  assert.equal(ending(walk), 'nothing');
  // No cooking is something to save, and so is one meal among the days left.
  assert.equal(ending(withChange(walk, { state: 'nobody' })), 'save');
  assert.equal(ending(take(walk, 1, RICE)), 'save');
});

test('leaving theirs opens our other day with the same meal', async () => {
  const walk = { ...take(take(walkOf(planned(0), planned(1)), 0, SOUP), 1, RICE), at: null };
  const found = await reviewed(walk, [planned(0, { meal: RICE, revision: 1 }), planned(1)]);
  const { walk: next, again } = withTheirs(found.walk, DAYS[0]);
  assert.equal(again.date, DAYS[1]);
  assert.deepEqual(next.days.map((day) => day.state), ['left', 'open']);
  assert.equal(next.at, 1);
  assert.equal(next.single, true);
  assert.equal(next.days[0].revision, 1);

  const other = await reviewed(walk, [planned(0, { meal: STEW, revision: 1 }), planned(1)]);
  const kept = withTheirs(other.walk, DAYS[0]);
  assert.equal(kept.again, null);
  assert.equal(kept.walk.at, null);
  assert.deepEqual(kept.walk.days.map((day) => day.state), ['left', 'meal']);
});

test('whoever opens a day from the overview has seen what is planned there', async () => {
  const { walk } = await reviewed({ ...walkOf(planned(0)), at: null }, [planned(0, { meal: RICE, revision: 1 })]);
  const opened = take(withOpened(walk, 0), 0, SOUP);
  assert.equal(isClash(opened.days[0]), false);
  assert.equal(agreed(opened)[0].revision, 1);
  // A decided day is settled by the buttons, not by looking at it.
  const decided = withOpened(take(walk, 0, SOUP), 0);
  assert.equal(isClash(decided.days[0]), true);
});

test('the other evening of a dish goes away with the dish', () => {
  const [monday, tuesday] = [planned(0, { meal: STEW }), { ...planned(1, { meal: STEW }), cooked_on: DAYS[0] }];
  const walk = walkOf(monday);
  const says = (next) => losesDinner(next, tuesday);
  assert.equal(says(walk), false, 'nothing was decided yet');
  assert.equal(says(take(walk, 0, SOUP)), true);
  assert.equal(says(withChange(walk, { state: 'nobody' })), true);
  assert.equal(says(withChange(walk, { state: 'left' })), false);
  assert.equal(says(take(walk, 0, STEW)), false);
  assert.equal(losesDinner(take(walk, 0, SOUP), planned(1, { meal: STEW })), false);
});

test('past days and removed meals drop out', async () => {
  const walk = { ...take(take(walkOf(planned(0), planned(1), planned(2)), 0, SOUP), 1, RICE), at: 2 };
  const found = await reviewed(walk, DAYS.map((_, at) => planned(at)), { gone: [RICE], past: [DAYS[0]] });
  assert.equal(found.over, 1);
  assert.deepEqual(found.lost, ['Rizoto']);
  assert.equal(found.walk.at, 1);
  assert.deepEqual(found.walk.days.map((day) => day.state), ['open', 'open']);
  assert.equal(found.isSaved, false);
});

test('leaving an empty day is not the same as leaving a planned one', async () => {
  const walk = walkOf(planned(0), planned(1, { meal: SOUP, revision: 1 }));
  assert.deepEqual(walk.days.map((day) => day.planned), [false, true]);
  const { walk: next } = await reviewed(walk, [planned(0), planned(1, { revision: 2 })]);
  assert.deepEqual(next.days.map((day) => day.planned), [false, false]);
});

test('the question tells what was agreed on, without the day asked about', () => {
  let walk = take(walkOf(planned(0), planned(1)), 0, SOUP);
  walk = withDay(walk, planned(2), 'family');
  assert.equal(walk.at, 2);
  assert.deepEqual(question(walk, DAYS[2]).days, [
    { date: DAYS[0], who: 'two', meal_id: SOUP.id },
    { date: DAYS[1], who: 'two', meal_id: null },
    { date: DAYS[2], who: 'family', meal_id: null },
  ]);
});

test('a long meal refused for a working day is still offered for the weekend', () => {
  const saturday = { date: '2027-01-09', who: 'two', meal: null, revision: 0 };
  const asked = (walk) => [DAYS[1], saturday.date].map((date) => question(walk, date).refused);
  let walk = withRefused(withRefused(walkOf(planned(0), planned(1), saturday), SOUP.id, false), STEW.id, true);
  assert.deepEqual(asked(walk), [[SOUP.id, STEW.id], [SOUP.id]]);
  const isValid = (day, meal) => isOfferValid(walk, { ...day, state: 'open', offer: { meal } });
  assert.deepEqual([isValid(planned(1), STEW), isValid(saturday, STEW), isValid(saturday, SOUP)], [false, true, false]);
  assert.deepEqual(asked(withoutRefused(walk, STEW.id)), [[SOUP.id], [SOUP.id]]);
  assert.deepEqual(asked(withoutRefused(walk)), [[], []]);
  // Refused on Saturday too, it is not offered there either.
  assert.deepEqual(asked(withRefused(walk, STEW.id, false))[1], [SOUP.id, STEW.id]);

  // A walk begun before an update of the app goes on.
  const { refused_on_workdays: _, ...older } = walkOf(planned(0));
  assert.deepEqual(asked({ ...older, refused: [SOUP.id] }), [[SOUP.id], [SOUP.id]]);
  walk = withRefused(older, STEW.id, true);
  assert.deepEqual(asked(walk), [[STEW.id], []]);
});

test('an evening said to be without meat meanwhile keeps what was agreed on, and drops the offer', async () => {
  const start = walkOf(planned(0), planned(1));
  const walk = { ...take(start, 0, STEW), at: 1 };
  walk.days[1] = { ...walk.days[1], offer: { meal: RICE } };
  const now = [0, 1].map((at) => ({ ...planned(at), is_meatless: true }));
  const { walk: next } = await reviewed(walk, now);
  assert.deepEqual(next.days.map((day) => day.is_meatless), [true, true]);
  assert.deepEqual(next.days.map((day) => day.offer?.meal.id), [STEW.id, undefined]);
  // Nothing changed for the evenings since: the offer stays.
  next.days[1] = { ...next.days[1], offer: { meal: SOUP } };
  assert.equal((await reviewed(next, now)).walk.days[1].offer.meal.id, SOUP.id);
  // A walk kept in the phone by the page of before.
  delete walk.days[1].is_meatless;
  assert.equal((await reviewed(walk, [planned(0), planned(1)])).walk.days[1].offer.meal.id, RICE.id);
});
