// The walk through the days of a week and the overview at its end.

import { Conflict, post } from '../api.js';
import { dotted, h, icon, notice, redraw, sheet } from '../dom.js';
import { addDays, dayMonth, forWhom, minutes, plural, shortDay, tied, weekday } from '../format.js';
import { thumb } from '../photo.js';
import {
  agreed, dropWalk, isOfferValid, keepWalk, question, review, whatChanged, withChange, withDay,
} from '../walk.js';
import { mealSelect, notForKids, offerPlate, refuse, takeBack, undoButton } from './offer.js';

const STATES = { meal: 'vybráno', nobody: 'nevaříme', left: 'přeskočeno' };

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
        days: [0, 1, 2, 3, 4, 5, 6].map((day) => ({ date: addDays(next.monday, day), meal_id: null })),
      });
      keep(next);
      redraw(body, overview(week));
      scrollTo(0, 0);
      return;
    }
    const day = next.days[next.at];
    if (isOfferValid(next, day)) {
      keep(next);
      redraw(body, card(0));
      return;
    }
    const { suggestion, refused_fit: refusedFit } = await post('/planning/offer', question(next, day.date));
    keep(withChange(next, { offer: suggestion }));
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
    keep({
      ...withChange(walk, { state: 'open', offer: null, undo: [...undo, said] }),
      refused: said.kind === 'refused' ? [...walk.refused, offer.meal.id] : walk.refused,
    });
    await show(walk);
  });

  const undoLast = async () => {
    const { undo } = walk.days[walk.at];
    const offer = await takeBack(undo.at(-1));
    await show({
      ...withChange(walk, { state: 'open', offer, undo: undo.slice(0, -1) }),
      refused: walk.refused.filter((id) => id !== offer.meal.id),
    });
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
    const { date, who, state, offer, undo } = walk.days[walk.at];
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
            !walk.single && `${walk.at + 1} z ${walk.days.length}`, forWhom(who), STATES[state]))),
        undo.length > 0 && undoButton(undo.at(-1), step(undoLast))),
      offer ? offerPlate(offer) : nothingLeft(refusedFit, who),
      offer
        ? h('div', { class: 'actions' },
          h('button', {
            class: 'primary', 'data-focus': 'accept', 'data-autofocus': true, onclick: answer(() => decide({ state: 'meal' })),
          }, 'Beru'),
          h('button', { 'data-focus': 'refuse', onclick: turnDown((shown) => refuse(shown, 'planning')) }, 'Nemáme chuť'))
        : h('div', { class: 'actions' },
          refusedFit > 0 && h('button', {
            class: 'primary', 'data-autofocus': true, onclick: step(() => show({ ...walk, refused: [] })),
          }, 'Projít je znovu'),
          h('button', { class: refusedFit ? null : 'primary', onclick: pickFromList }, 'Vybrat ze seznamu')),
      h('div', { class: 'more' },
        chip('nobody', 'Nevaříme', step(() => decide({ state: 'nobody' }))),
        chip('skip', offer ? 'Přeskočit' : 'Nechat prázdné', step(() => decide({ state: 'left' }))),
        offer && chip('list', 'Ze seznamu', pickFromList),
        offer && who === 'family' && chip('kids', 'Děti\u00a0to nejedí', turnDown(notForKids))),
    ];
  };

  const nothingLeft = (refusedFit, who) => h('div', { class: 'plate offer', 'aria-live': 'polite' },
    h('h1', {}, refusedFit ? 'Nic dalšího už není' : 'Na tenhle den se nic nehodí'),
    h('p', { class: 'meta' }, refusedFit
      ? `Zbývá jen to, na co nebyla chuť: ${plural(refusedFit, 'jídlo', 'jídla', 'jídel')}.`
      : `Všechna jídla${who === 'family' ? ', která jedí i děti,' : ''} už jsou v jiném dni.`));

  // ── overview ───────────────────────────────────────────────────────────

  const overview = (week) => {
    const isClash = walk.days.some((day) => day.theirs);
    return [
      h('h1', {}, 'Přehled týdne'),
      h('p', { class: 'meta' }, isClash
        ? 'Některý den mezitím změnil někdo jiný. Vyber, co platí.'
        : 'Klepnutím den změníš. Zatím není nic uložené.'),
      h('ol', { class: 'week overview' }, week.filter(({ past }) => !past).map(({ now }) => {
        const at = walk.days.findIndex((day) => day.date === now.date);
        return row(now, walk.days[at], at);
      })),
      h('div', { class: 'dock' },
        h('button', {
          class: 'primary', 'data-focus': 'save', 'data-autofocus': true,
          disabled: isClash || !agreed(walk).length, onclick: step(save),
        }, 'Uložit týden')),
    ];
  };

  /** A day as it is going to be: from the walk, or else as it is planned `now`. */
  const row = (now, day, at) => {
    const isDecided = day?.state === 'meal' || day?.state === 'nobody';
    const { who, meal } = isDecided
      ? { who: day.state === 'nobody' ? 'nobody' : day.who, meal: day.state === 'meal' && day.offer.meal }
      : now;
    const open = day
      ? () => show({ ...walk, at, single: true })
      : () => show(withDay(walk, now, now.who === 'nobody' ? 'two' : now.who));
    return h('li', { class: isDecided ? null : 'as-it-was' },
      h('span', { class: 'day' }, shortDay(now.date), h('small', {}, dayMonth(now.date))),
      meal ? thumb(meal) : h('span', { class: 'thumb none' }),
      h('div', { class: 'dish' },
        h('button', {
          class: 'dish-name', 'data-focus': `day-${now.date}`, disabled: Boolean(day?.theirs), onclick: step(open),
        }, meal ? tied(meal.name) : who === 'nobody' ? 'Nevaříme' : 'Zatím nic'),
        meal && h('small', {}, dotted(
          isDecided ? meal.tip && 'nové jídlo' : 'už naplánováno', forWhom(who), minutes(meal.minutes)))),
      day?.theirs ? clash(day) : icon('edit'));
  };

  /** Somebody else changed the day: whose is it going to be? */
  const clash = (day) => {
    const { theirs } = day;
    const settled = (change) => step(() => show({
      ...walk,
      days: walk.days.map((other) => (other === day ? { ...day, theirs: null, revision: theirs.revision, ...change } : other)),
    }));
    const what = theirs.meal ? tied(theirs.meal.name) : theirs.who === 'nobody' ? 'nevaří se' : 'nic';
    return h('div', { class: 'clash' },
      h('p', {}, `Někdo jiný tam dal: ${what}`),
      h('button', { class: 'chip', onclick: settled({ state: 'left' }) }, 'Nechat to tak'),
      h('button', { class: 'chip', onclick: settled({}) }, 'Dát tam naše'));
  };

  const save = async () => {
    try {
      await post('/planning/save', { days: agreed(walk) });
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
    dropWalk();
    location.hash = `#/tyden/${walk.monday}`;
    notice('Týden je uložený.');
  };

  const showChanged = (found) => {
    if (found.walk.days.length) return show({ ...found.walk, at: null });
    dropWalk();
    return showSetup(null);
  };

  return show;
}
