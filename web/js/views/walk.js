// The walk through the days of a week and the overview at its end.

import { Conflict, post } from '../api.js';
import { dotted, h, icon, lookAt, notice, redraw, sheet } from '../dom.js';
import { addDays, dayMonth, daysAsObject, forWhom, fromDay, minutes, outOf, plural, shortDay, tied, weekday } from '../format.js';
import { thumb } from '../photo.js';
import {
  agreed, dropWalk, ending, isClash, isDecided, isOfferValid, keepWalk, losesDinner, question, review, whatChanged,
  withChange, withDay, withOpened, withOurs, withRefused, withTheirs, withoutRefused,
} from '../walk.js';
import { sayDoubles } from './doubles.js';
import { clashOf } from './meatless.js';
import { changed } from './move.js';
import { mealSelect, notForKids, offerPlate, refuse, takeBack, undoButton } from './offer.js';
import { leaveUndo } from './undo.js';

const STATES = { meal: 'vybráno', nobody: 'nevaříme', left: 'beze změny' };

const ENDINGS = {
  unsettled: 'Některý den mezitím změnil někdo jiný. Vyberte, co platí.',
  save: 'Klepnutím den změníte. Zatím není nic uložené.',
  nothing: 'Klepnutím den změníte. Není co ukládat, týden zůstane, jak je.',
};

const planOf = ({ who, meal }) => (meal ? tied(meal.name) : who === 'nobody' ? 'nevaří se' : 'nic');

/**
 * Returns a function that draws a walk into `body`. `showSetup` goes back to
 * the choice of days. A step asks the server first and only then it is kept
 * and drawn, so one that fails changes nothing.
 */
export function walkScreen({ body, today, showSetup }) {
  let walk;
  let busy = false;

  /** A listener for one step; only one runs at a time, whatever is tapped. */
  const step = (work) => async () => {
    if (busy) return;
    busy = true;
    body.setAttribute('aria-busy', 'true');
    try {
      await work();
    } finally {
      busy = false;
      body.removeAttribute('aria-busy');
    }
  };

  const keep = (next) => {
    walk = next;
    keepWalk(walk, today);
  };

  const show = async (next) => {
    if (next.at === null) {
      const week = await post('/planning/review', {
        days: [0, 1, 2, 3, 4, 5, 6].map((offset) => addDays(next.monday, offset)).map((date) => ({
          date, meal_id: next.days.find((day) => day.date === date && day.state === 'meal')?.offer.meal.id ?? null,
        })),
      });
      keep(next);
      redraw(body, overview(week));
      lookAt(body);
      return;
    }
    const day = next.days[next.at];
    if (isOfferValid(next, day)) {
      keep(next);
      redraw(body, card(0));
      return;
    }
    const { suggestion, refused_fit: refusedFit, is_meatless: isMeatless } = await post('/planning/offer', question(next, day.date));
    keep(withChange(next, { offer: suggestion, is_meatless: isMeatless }));
    redraw(body, card(refusedFit));
  };

  // ── one day ────────────────────────────────────────────────────────────

  /** Decides about the day and goes on. */
  const decide = (change) => {
    const isLast = walk.single || walk.at + 1 >= walk.days.length;
    return show({ ...withChange(walk, change), at: isLast ? null : walk.at + 1, single: false });
  };

  /**
   * An answer to the offer. There is none when the last one was turned down and
   * the connection got lost before the next: then that one is asked for again.
   */
  const answer = (work) => step(() => (walk.days[walk.at].offer ? work() : show(walk)));

  /** Turns the offer down in a way that can be taken back. */
  const turnDown = (say) => answer(async () => {
    const { offer, undo } = walk.days[walk.at];
    const said = await say(offer);
    // It is said, whether the next offer comes or not.
    const next = withChange(walk, { state: 'open', offer: null, undo: [...undo, said] });
    keep(said.kind === 'refused' ? withRefused(next, offer.meal.id, said.isOnWorkdays) : next);
    await show(walk);
  });

  const undoLast = async () => {
    const { undo } = walk.days[walk.at];
    const offer = await takeBack(undo.at(-1));
    await show(withoutRefused(withChange(walk, { state: 'open', offer, undo: undo.slice(0, -1) }), offer.meal.id));
  };

  const goBack = () => {
    if (walk.single) return show({ ...walk, at: null, single: false });
    return walk.at > 0 ? show({ ...walk, at: walk.at - 1 }) : showSetup(walk);
  };

  const pickFromList = async () => {
    const day = walk.days[walk.at];
    const pick = await mealSelect(day.offer?.meal.id);
    let meal = null;
    await sheet(`${weekday(day.date)} ${dayMonth(day.date)}`, (close) => h('form', {
      onsubmit: () => {
        meal = pick.chosen();
        close();
      },
    },
    h('label', { for: 'pick' }, 'Jídlo'),
    pick.element,
    h('div', { class: 'actions' }, h('button', { class: 'primary' }, 'Vybrat'))));
    if (!meal) return;
    const { id, name, minutes: time, photo, tip, revision } = meal;
    await step(() => decide({ state: 'meal', offer: { meal: { id, name, minutes: time, photo, tip, revision } } }))();
  };

  const card = (refusedFit) => {
    const { date, who, state, offer, undo, planned, theirs, is_meatless: isMeatless } = walk.days[walk.at];
    // A day without a plan has nothing to be left as it is: nobody cooks, or nobody chose it.
    const isTaken = Boolean(planned || theirs);
    const chip = (key, label, onclick) => h('button', { class: 'chip', 'data-focus': key, onclick }, label);
    return [
      h('header', { class: 'walk-header' },
        h('button', {
          class: 'icon-button', 'data-focus': 'back', onclick: step(goBack),
          'aria-label': walk.single ? 'Zpátky na přehled' : walk.at ? 'O den zpátky' : 'Zpátky na výběr dnů',
        }, icon('previous')),
        h('div', {},
          h('p', { class: 'walk-day' }, `${weekday(date)} ${dayMonth(date)}`),
          h('p', { class: 'meta' }, dotted(
            !walk.single && outOf(walk.at + 1, walk.days.length), forWhom(who), isMeatless && 'bez masa', STATES[state]))),
        undo.length > 0 && undoButton(undo.at(-1), step(undoLast))),
      theirs && h('p', { class: 'meta theirs' }, `Někdo jiný tam dal: ${planOf(theirs)}`),
      offer ? offerPlate(offer) : nothingLeft(refusedFit, who, isMeatless),
      offer
        ? h('div', { class: 'actions' },
          h('button', {
            class: 'primary', 'data-focus': 'accept', 'data-autofocus': true, onclick: answer(() => decide({ state: 'meal' })),
          }, 'Beru'),
          h('button', { 'data-focus': 'refuse', onclick: turnDown((shown) => refuse(shown, 'planning', date)) }, 'Nemáme chuť'))
        : h('div', { class: 'actions' },
          refusedFit > 0 && h('button', {
            class: 'primary', 'data-autofocus': true, onclick: step(() => show(withoutRefused(walk))),
          }, 'Projít je znovu'),
          h('button', { class: refusedFit ? null : 'primary', onclick: pickFromList }, 'Vybrat ze seznamu')),
      h('div', { class: 'more' },
        chip('nobody', 'Nevaříme', step(() => decide({ state: 'nobody' }))),
        offer && who === 'family' && chip('kids', 'Děti\u00a0to nejedí', turnDown(notForKids)),
        offer && chip('list', 'Ze\u00a0seznamu', pickFromList),
        isTaken && chip('leave', 'Nechat, jak\u00a0je', step(() => decide({ state: 'left' })))),
    ];
  };

  const nothingLeft = (refusedFit, who, isMeatless) => h('div', { class: 'plate offer', 'aria-live': 'polite' },
    h('h1', {}, refusedFit ? 'Nic dalšího už není' : 'Na tenhle den se nic nehodí'),
    h('p', { class: 'meta' }, refusedFit
      ? `Zbývá jen to, na co nebyla chuť: ${plural(refusedFit, 'jídlo', 'jídla', 'jídel')}.`
      : isMeatless ? 'Víc jídel bez masa v\u00a0seznamu není.'
        : `Všechna jídla${who === 'family' ? ', která jedí i děti,' : ''} už jsou v jiném dni.`));

  // ── overview ───────────────────────────────────────────────────────────

  const overview = (week) => {
    const end = ending(walk);
    const unsettled = walk.days.filter(isClash).map(({ date }) => date);
    return [
      h('h1', {}, 'Přehled týdne'),
      h('p', { class: 'meta' }, ENDINGS[end]),
      h('ol', { class: 'week overview' }, week.filter(({ past }) => !past).map(({ now, eaters, clash }) => {
        const at = walk.days.findIndex((day) => day.date === now.date);
        return row(now, eaters, walk.days[at], at, clash);
      })),
      h('div', { class: 'dock' },
        unsettled.length > 0 && h('p', { class: 'meta' }, `Nejdřív vyberte, co platí na ${daysAsObject(unsettled)}.`),
        h('button', {
          class: 'primary', 'data-focus': 'save', 'data-autofocus': true,
          disabled: end === 'unsettled', onclick: step(end === 'nothing' ? finish : save),
        }, end === 'nothing' ? 'Hotovo' : 'Uložit týden')),
    ];
  };

  /**
   * A day as it is going to be: from the walk, or else as it is planned `now`.
   * `eaters` will most likely be there if it is cooked after all. `ourClash` is of the
   * meal of the walk, see `clashOf`.
   */
  const row = (now, eaters, day, at, ourClash) => {
    const isOurs = Boolean(day) && isDecided(day);
    const isUnsettled = Boolean(day) && isClash(day);
    const isLost = !isOurs && losesDinner(walk, now);
    const { who, meal } = isOurs
      ? { who: day.state === 'nobody' ? 'nobody' : day.who, meal: day.state === 'meal' && day.offer.meal }
      : { who: now.who, meal: !isLost && now.meal };
    const says = meal && clashOf(isOurs ? { clash: ourClash } : now);
    const open = day
      ? () => show(withOpened(walk, at))
      : () => show(withDay(walk, now, eaters));
    return h('li', { class: isOurs || isLost ? null : 'as-it-was', 'data-look': isUnsettled },
      h('span', { class: 'day' }, shortDay(now.date), h('small', {}, dayMonth(now.date))),
      meal ? thumb(meal) : h('span', { class: 'thumb none' }),
      h('div', { class: 'dish' },
        h('button', {
          class: 'dish-name', 'data-focus': `day-${now.date}`, disabled: isUnsettled, onclick: step(open),
        }, meal ? tied(meal.name) : who === 'nobody' ? 'Nevaříme' : 'Zatím nic'),
        isLost && h('small', {}, `odpadne ${tied(now.meal.name)} ${fromDay(now.cooked_on)}`),
        meal && h('small', {}, dotted(
          isOurs ? meal.tip && 'nové jídlo' : 'už naplánováno', forWhom(who), (isOurs || !now.cooked_on) && minutes(meal.minutes),
          now.is_meatless && !says && 'bez masa')),
        says && h('small', {}, says)),
      isUnsettled ? clash(day) : icon('edit'));
  };

  /** Somebody else changed the day: whose is it going to be? */
  const clash = (day) => {
    const { theirs } = day;
    const leaveTheirs = async () => {
      const { walk: next, again } = withTheirs(walk, day.date);
      await show(next);
      if (again) notice(`${theirs.meal.name} už v týdnu bude. Vyberte jiné jídlo na ${daysAsObject([again.date])}.`);
    };
    return h('div', { class: 'clash' },
      h('p', {}, `Někdo jiný tam dal: ${planOf(theirs)}`),
      h('button', { class: 'chip', onclick: step(leaveTheirs) }, 'Nechat jejich'),
      h('button', { class: 'chip', onclick: step(() => show(withOurs(walk, day.date))) }, 'Dát tam naše'));
  };

  /** Ends the walk and shows its week. */
  const finish = () => {
    dropWalk();
    location.hash = `#/tyden/${walk.monday}`;
  };

  const save = async () => {
    let answer = null;
    try {
      answer = await post('/planning/save', { days: agreed(walk) });
    } catch (error) {
      if (!(error instanceof Conflict)) throw error;
      const found = await review(walk);
      // Was it this very walk, and only the answer got lost?
      if (!found.isSaved) {
        await showChanged(found);
        notice(whatChanged(found) || error.message);
        return;
      }
    }
    finish();
    const isSaved = 'Týden je uložený.';
    if (!answer) {
      notice(isSaved);
      return;
    }
    const says = [isSaved, ...sayDoubles(answer.doubles)].join(' ');
    leaveUndo(changed(says, answer));
  };

  const showChanged = (found) => {
    if (found.walk.days.length) return show({ ...found.walk, at: null });
    dropWalk();
    return showSetup(null);
  };

  return show;
}
