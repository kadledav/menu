// Tonight: the planned dinner, or three offers at once until somebody agrees; one by one
// for whoever wants to say why not. What the offers go by is guessed and can be changed;
// nothing has to be answered.

import { ApiError, get, post, put } from '../api.js';
import { asking, dropAsked, keepAsked, knownAsked } from '../asked.js';
import { startedDish } from '../cooking.js';
import { dotted, h, hasUnsavedInput, icon, notice, redraw, sheet } from '../dom.js';
import { dropEvening, keepEvening, knownEvening } from '../evening.js';
import { TIME_LIMITS, addDays, alsoOn, dayMonth, fewNames, forWhom, fromDay, minutes, portions, tied, todayHere, weekday } from '../format.js';
import { photo } from '../photo.js';
import { share } from '../share.js';
import { shop } from '../shop.js';
import { waysBack } from '../ways.js';
import { cookLink, goOnLink, otherTimes } from './cooking.js';
import { eatersField } from './eaters.js';
import { freezerLine } from './freezer.js';
import { hurry, nothingQuick, standsIn } from './hurry.js';
import { changed, cookOnce, cookTwice, openMove, openReplacing, swapTonight } from './move.js';
import { notForKids, offerPlate, refuse, takeBack, undoButton } from './offer.js';
import { questionLine } from './question.js';
import { recipeBody } from './recipe.js';
import { swapChoice } from './swap.js';
import { idsOf, refuseThree, shownAgain, takeBackThree, threePlates } from './three.js';
import { openUncooked } from './uncooked.js';

const QUESTIONS = [
  { key: 'who', ask: 'Kdo dnes večeří?', options: [['two', 'My dva'], ['family', 'Celá rodina']] },
  { key: 'time', ask: 'Kolik je času na vaření?', options: TIME_LIMITS },
  { key: 'home', ask: 'Vařit hlavně z toho, co je doma?', options: [['yes', 'Ano'], ['no', 'Nemusí být']] },
];

const CHIPS = { time: { '': 'Na čase nezáleží' }, home: { use_up: 'Hlavně spotřebovat', yes: 'Z toho, co je doma', no: 'Klidně dokoupit', new: 'I\u00a0něco nového' } };

/** Looks whether the dinner on the screen is still the one of today; set by the screen. */
let lookAgain = async () => {};

/** To be called when somebody comes back to the page. */
export const tonightAgain = () => lookAgain();

/** Sends what waits in the phone, and says so when the server refused some of it. */
async function sendWaiting() {
  if (shop.isWaiting()) await shop.sync();
  const [refused] = shop.takeRefused();
  if (refused) notice(refused);
}

export async function tonight(start) {
  const { today, monday, meal_count: count, tip_count: tips } = start;
  // What waits here may be the answer to the question of today.
  await sendWaiting();
  const {
    day: shownDay, eaters, question: asked, freezer: frozen, max_minutes: usualTime, waiting,
  } = await get('/today');
  let day = shownDay;
  const body = h('div', { class: 'tonight' });
  const answers = {};
  let refused = [];
  // Answers to the offers that can be taken back, the last one at the end.
  let undo = [];
  // The offers that were at once on the screen and nobody turned down one by one.
  let three = [];
  // Are they still all that were offered together, and was somebody else asked about them?
  let isWhole = false;
  let isSent = false;
  let isOneByOne = false;
  const ways = waysBack(body);
  const draw = (...content) => {
    redraw(body, ...content);
    ways.drawn();
  };
  // What became of the dinner that was planned before the one of now, the revision of the
  // day it is true for, and whether it is true of the other days.
  let replaced = null;
  // The recipe on the screen.
  let recipe = null;
  // Marked food and whether there is any, for the question about it.
  let atHome = [];
  // Is something offered on the screen, and how is that drawn again? It changes with the
  // food to be used up.
  let isOffering = false;
  let offerAgain = null;
  let question = null;
  let line = null;
  // What was said of the dinner of yesterday, with the way back, over a question about food
  // that is left by that.
  let said = null;
  const askAbout = (now) => {
    if (now?.kind === 'taste') said = null;
    else if (now && question?.kind === 'taste' && !line.isAsked()) said = line;
    question = now;
    line = now && questionLine(now, async (isLacking) => {
      if (isOffering) await offerAgain();
      else if (isLacking) await redrawDay();
    }, ways, today);
  };
  askAbout(asked);
  /** One question at a time, the one that the server has now. What was answered stays. */
  const askNext = async (now) => {
    if (said && !await said.isTrue()) said = null;
    if (line && !await line.isTrue()) question = line = null;
    if (line?.isDeciding()) return;
    if (!line || line.isAsked() || now?.kind === 'left') askAbout(now);
  };
  const isAllTrue = async () => (await Promise.all([replaced, said, line].map((one) => !one || one.isTrue()))).every(Boolean);
  const freezer = freezerLine(ways);
  freezer.draw(frozen);

  const urgentQuestion = () => question?.kind === 'left' && line.element;
  /**
   * What is said under the dinner: first the way back from what was just done, then what has
   * to be done tonight, and what is only asked about at the end.
   */
  const quietLines = () => [whatChanged(), freezer.element, said?.element, line?.element];
  /** How yesterday was can wait until tonight is settled; food that was left cannot. */
  const urgentLines = () => [whatChanged(), freezer.element, urgentQuestion()];

  /** After a hurry, on whichever phone, the way back is there for the rest of the evening. */
  const noteWaiting = (planned) => {
    if (planned) noteChange(standsIn(day, planned));
  };

  /** The offers that were here before for the same evening: over the same dinner, or none. */
  const askedBefore = () => knownAsked(today, day.meal?.id);

  /** After a change of the plan: it may leave food to be used up, or take it again. */
  const load = async () => {
    const now = await get('/today');
    day = now.day;
    if (replaced && (replaced.revision !== day.revision || !await replaced.isTrue())) replaced = null;
    if (!replaced) noteWaiting(now.waiting);
    freezer.draw(now.freezer);
    if (!day.meal) dropEvening();
    // Decided, here or on the other phone.
    if (day.who === 'nobody' || !askedBefore()) dropAsked();
    await askNext(now.question);
  };

  const recipeOf = ({ meal, who }) => `/meals/${meal.id}?who=${who}&date=${today}`;

  const showPlanned = async () => {
    isOffering = false;
    const { id } = day.meal;
    recipe = await get(recipeOf(day));
    keepEvening({ date: today, who: day.who, recipe, cooked: Boolean(day.cooked_on) });
    // Takes the focus, so that the meal is read out before the buttons.
    draw(
      otherTimes(id),
      h('div', { class: recipe.photo ? 'plate planned served' : 'plate planned', tabindex: -1, 'data-autofocus': true },
        photo(recipe),
        h('h1', {}, tied(recipe.name)),
        h('button', { class: 'eaters', 'aria-label': `${forWhom(day.who)}, ${portions(recipe.portions)}. Změnit`, onclick: changeEaters },
          dotted(forWhom(day.who), portions(recipe.portions)), icon('edit')),
        (day.cooked_on || day.again || recipe.minutes) && h('p', { class: 'meta' }, day.cooked_on ? againFrom(day.cooked_on, today)
          : dotted(minutes(recipe.minutes), day.again && `vaří se ${againOn(day.again, today)}`)),
        recipe.missing.length > 0 && h('p', { class: 'lacking' },
          h('a', { href: `#/nakup/${monday}`, onclick: () => shop.open(monday, today) }, `Chybí: ${fewNames(recipe.missing, 3)}`))),
      !day.cooked_on && cookLink(recipe, day.who, today),
      h('div', { class: 'quiet' },
        h('button', { class: 'button', onclick: chooseAnother }, 'Něco jiného'),
        h('button', { class: 'button', onclick: move }, 'Přesunout')),
      dishChip(),
      quietLines(),
      // Nobody needs amounts of what is cooked already.
      day.cooked_on ? h('p', {}, h('a', { href: `#/jidla/${id}` }, 'Recept')) : [
        recipeBody(recipe),
        h('p', {}, h('a', { href: `#/jidla/${id}/upravit` }, 'Upravit recept')),
      ]);
  };

  /** What was just done with the plan, until it changes again. */
  const whatChanged = () => replaced?.revision === day.revision && replaced.line;
  const noteChange = (done, again) => {
    replaced = { line: replacedLine(done, again), revision: day.revision, isTrue: done.isTrue };
  };
  /** `again` draws what was there before, when it was not the dinner of today. */
  const showChange = async (done, again = () => showDay()) => {
    if (!done) return;
    await load();
    noteChange(done, again);
    await showDay();
  };

  const twiceButton = (kind, onclick) => h('button', { type: 'button', class: kind, 'data-focus': 'twice', onclick },
    day.again ? 'Uvařit jen na dnešek' : 'Uvařit i\u00a0na zítra');
  /** The first evening is not asked about while there is a second one. */
  const notCookedChip = () => h('button', {
    class: 'chip', onclick: async () => {
      await openUncooked(day.cooked_on, today);
      await redrawDay();
    },
  }, day.cooked_on === addDays(today, -1) ? 'Včera jsme nevařili' : 'Nakonec jsme nevařili');
  /** What else can be said of the dish of today, when it is likely. */
  const dishChip = () => (day.cooked_on || day.again || recipe.for_two_evenings) && h('div', { class: 'more' },
    day.cooked_on ? notCookedChip() : twiceButton('chip', changeTwice));
  const changeTwice = async () => showChange(await (day.again ? cookOnce : cookTwice)(day, today));

  const changeEaters = async () => {
    let isChanged = false;
    let isTwice = false;
    let calledOff = null;
    await sheet('Dnešní večeře', (close) => {
      const field = eatersField(day, start);
      const submit = async (event) => {
        event.preventDefault();
        const who = field.who();
        const { name } = day.meal;
        const answer = await put(`/day/${today}`, {
          who, meal_id: who === 'nobody' ? null : day.meal.id, revision: day.revision, portions: field.portions(),
        });
        if (who === 'nobody') calledOff = changed(`${tied(name)}: vyřazeno z\u00a0plánu`, answer);
        isChanged = true;
        close();
      };
      const twice = () => {
        isTwice = true;
        close();
      };
      return h('form', { onsubmit: submit }, field.element,
        h('div', { class: 'actions' }, h('button', { class: 'primary' }, 'Uložit')),
        !day.cooked_on && twiceButton('plain', twice));
    });
    if (isTwice) await changeTwice();
    if (!isChanged) return;
    if (calledOff) {
      await showChange(calledOff);
      return;
    }
    await load();
    await showDay();
  };

  const move = async () => {
    const done = await openMove(day, today);
    if (!done) return;
    await showChange(done);
    lookAtReplaced();
  };

  const showNobody = () => {
    isOffering = false;
    draw(
      otherTimes(),
      h('div', { class: 'plate' }, h('h1', {}, 'Dnes se nevaří')),
      h('button', { class: 'wide', onclick: choose }, 'Přece jen něco vybrat'),
      quietLines());
  };

  const save = async (who, meal) => {
    const kept = who === day.who ? day.portions : null;
    const answer = await put(`/day/${today}`, { who, meal_id: meal, revision: day.revision, portions: kept });
    await load();
    return answer;
  };

  const cookNothing = async () => {
    await save('nobody', null);
    showNobody();
  };

  /** Agrees with the offer. A dinner that is planned already does not go away without a word. */
  const agree = async (meal) => {
    if (day.meal) {
      const done = await openReplacing(day, meal, answers.who);
      if (!done) return;
      await showChange(done, () => {
        remember();
        return showDay();
      });
    } else {
      const shown = [...body.childNodes];
      await showChange(changed('Večeře je vybraná.', await save(answers.who, meal.id)), () => {
        isOffering = true;
        remember();
        draw( shown);
      });
    }
    lookAtReplaced();
  };
  /** The top, unless the way back or what is asked about the food would be under the edge. */
  const lookAtReplaced = () => {
    scrollTo(0, 0);
    if (replaced?.line.isConnected) (urgentQuestion() || replaced.line).scrollIntoView({ block: 'nearest' });
  };
  /** `again` draws what was there before, when it was not the dinner of today. */
  const replacedLine = ({ says, undo: putBack }, again = () => showDay()) => h('div', { class: 'question' },
    h('p', { role: 'status' }, says),
    h('div', {}, ways.add(h('button', {
      class: 'chip small', 'aria-label': 'Vrátit původní plán',
      onclick: async () => {
        await putBack();
        replaced = null;
        await load();
        await again();
        scrollTo(0, 0);
      },
    }, 'Vrátit'))));

  const forget = () => {
    refused = [];
    undo = [];
    three = [];
    dropAsked();
  };

  /** What the offers go by; tapping one asks about it. */
  const given = () => h('p', { class: 'given' }, QUESTIONS
    .filter(({ key }) => key !== 'home' || atHome.length || tips)
    .map((asked) => {
      const { key, ask: text, options } = asked;
      // "Ano" or "Je to jedno" say nothing without the question.
      const label = CHIPS[key]?.[answers[key]] ?? options.find(([value]) => value === answers[key])?.[1] ?? `Do ${minutes(answers.time)}`;
      return h('button', { class: 'chip', 'aria-label': `${text} ${label}. Změnit`, onclick: () => ask(asked) }, label);
    }));

  const ask = ({ key, ask: text, options }) => draw(
    h('h1', {}, tied(text)),
    h('div', { class: 'answers' }, (key === 'home' ? homeOptions(atHome, tips) : options).map(([value, label]) =>
      h('button', {
        class: value === answers[key] ? 'primary' : null, 'data-autofocus': value === answers[key],
        onclick: () => {
          answers[key] = value;
          forget();
          return step();
        },
      }, label))));

  const wish = () => ({
    date: today,
    who: answers.who,
    max_minutes: answers.time ? Number(answers.time) : null,
    prefer_at_home: answers.home === 'yes',
    use_up: answers.home === 'use_up',
    new_dishes: answers.home === 'new',
    exclude: day.meal ? [...refused, day.meal.id] : refused,
  });
  const showOffer = (content) => draw( otherTimes(), given(), content, urgentLines());

  /** The next offers. */
  const step = async () => {
    if (isOneByOne) {
      const suggestion = three[0] ?? (await post('/suggest', wish())).suggestion;
      showOffer(suggestion ? offer(suggestion) : nothingLeft());
      return;
    }
    three = (await post('/today/three', wish())).offers;
    isWhole = true;
    isSent = false;
    showThree();
  };
  /** For whoever comes back here. */
  const remember = () => {
    if (isWhole && three.length) keepAsked({ date: today, over: day.meal?.id, answers, meals: idsOf(three), isSent });
  };
  const showThree = () => {
    remember();
    // One alone is no choice, but there may be more to say about it.
    const [only] = three;
    showOffer(three.length > 1 ? offerThree() : only ? offer(only) : nothingLeft());
  };
  const switchTo = async (oneByOne) => {
    isOneByOne = oneByOne;
    if (isOneByOne || !isWhole) await step();
    else showThree();
  };

  /** Turns the offer down in a way that can be taken back, and brings the next one. */
  const turnDown = async (shown, say) => {
    // Already said when only the next offer did not come the last time.
    if (undo.at(-1)?.offer.meal.id !== shown.meal.id) {
      undo.push({ ...await say(shown), before: { three, isWhole, isSent, isOneByOne } });
      if (undo.at(-1).kind === 'refused') refused.push(shown.meal.id);
      three = three.filter(({ meal }) => meal.id !== shown.meal.id);
      isWhole = false;
      dropAsked();
    }
    await step();
  };

  const noneOfThem = async () => {
    const shown = three;
    // The same when only the next ones did not come.
    if (undo.at(-1)?.offers !== shown) {
      undo.push({ ...await refuseThree(shown), before: { isSent, isOneByOne } });
      refused.push(...shown.map(({ meal }) => meal.id));
      dropAsked();
    }
    await step();
  };

  const undoLast = async () => {
    const last = undo.at(-1);
    const isThree = last.kind === 'three';
    const shown = isThree ? await takeBackThree(last) : [await takeBack(last)];
    undo.pop();
    refused = refused.filter((id) => !shown.some(({ meal }) => meal.id === id));
    ({ isSent, isOneByOne } = last.before);
    if (isThree) three = shown;
    // The one that is back may have a newer revision.
    else three = last.before.three.map((offered) => (offered.meal.id === shown[0].meal.id ? shown[0] : offered));
    isWhole = isThree || last.before.isWhole;
    remember();
    showOffer(isThree ? offerThree() : offer(shown[0]));
  };

  const send = async () => {
    // Before the messages open: the phone may close this page meanwhile.
    isSent = true;
    remember();
    await share(asking(three.map(({ meal }) => meal.name)), {
      copied: 'Otázka je zkopírovaná, stačí ji vložit do zprávy.', failed: 'Otázku se nepodařilo poslat.',
    });
  };

  const more = (...buttons) => h('div', { class: 'more' },
    undo.length > 0 && ways.add(undoButton(undo.at(-1), undoLast)),
    buttons, leave());
  const leave = () => (day.meal
    ? h('button', { class: 'chip', onclick: leaveIt }, 'Nechat, jak je')
    : h('button', { class: 'chip', onclick: cookNothing }, 'Nevaříme'));

  /** The planned dinner stays, so nobody is asked any more. */
  const leaveIt = async () => {
    dropAsked();
    await showDay();
  };

  const offerThree = () => h('div', { class: 'deal' },
    threePlates(three, agree),
    h('div', { class: 'actions' },
      h('button', { 'data-focus': 'accept-other', onclick: noneOfThem }, 'Nic z\u00a0toho'),
      h('button', { onclick: send }, 'Poslat')),
    more(h('button', { class: 'chip', onclick: () => switchTo(true) }, 'Po jednom')));

  const offer = (shown) => h('div', { class: 'deal' },
    offerPlate(shown),
    h('div', { class: 'actions' },
      h('button', {
        class: 'primary', 'data-focus': 'accept', 'data-autofocus': true,
        onclick: () => agree(shown.meal),
      }, 'Dáme si to'),
      h('button', {
        'data-focus': 'accept-other', onclick: () => turnDown(shown, (meal) => refuse(meal, 'tonight', today)),
      }, 'Něco jiného')),
    more(
      answers.who === 'family' && h('button', {
        class: 'chip', 'data-focus': 'kids', onclick: () => turnDown(shown, notForKids),
      }, 'Děti to nejedí'),
      isOneByOne && h('button', { class: 'chip', onclick: () => switchTo(false) }, 'Tři najednou')));

  /** The answer that most likely leaves nothing to offer, and what to say instead. */
  const tooStrict = () => {
    if (answers.home === 'yes') return { change: { home: 'no' }, says: 'Nabídnout i s\u00a0nákupem' };
    if (answers.time) return { change: { time: '' }, says: 'Nabídnout i delší vaření' };
    return null;
  };
  const nothingTitle = () => {
    if (answers.home === 'yes') return refused.length ? 'Z\u00a0toho, co je doma, už nic dalšího není' : 'Z\u00a0toho, co je doma, nic nevyjde';
    return refused.length ? 'Další takové jídlo už v seznamu není' : 'Nic takového v seznamu není';
  };
  const nothingLeft = (strict = tooStrict()) => h('div', {},
    h('div', { class: 'plate' },
      h('h1', {}, nothingTitle()),
      h('p', { class: 'meta' }, answers.home === 'yes'
        ? 'Na ostatní by se muselo moc dokoupit.' : 'Klepnutím nahoře změníte odpověď.')),
    strict && h('button', { class: 'primary wide', onclick: () => { Object.assign(answers, strict.change); return step(); } }, strict.says),
    refused.length > 0 && h('button', { class: 'wide', onclick: () => { forget(); return step(); } }, 'Projít je znovu'),
    more());

  /** Offers dinners at once, for those who usually eat that day. */
  const restart = async () => {
    isOffering = true;
    offerAgain = restart;
    forget();
    isOneByOne = false;
    atHome = (await get('/pantry')).filter((food) => !food.likely_gone);
    // Somebody marked it because it does not wait.
    const home = atHome.some((food) => food.use_up) ? 'use_up' : 'no';
    Object.assign(answers, { who: day.who === 'nobody' ? eaters : day.who, time: String(usualTime ?? ''), home });
    await step();
  };

  /** Shows the offers that were here before. Says whether any of them is left. */
  const showAsked = async () => {
    const asked = askedBefore();
    const offers = asked ? await shownAgain(asked.meals, asked.answers.who) : [];
    if (!offers.length) return false;
    isOffering = true;
    offerAgain = restart;
    atHome = (await get('/pantry')).filter((food) => !food.likely_gone);
    refused = [];
    undo = [];
    isOneByOne = false;
    Object.assign(answers, asked.answers);
    three = offers;
    isWhole = true;
    ({ isSent } = asked);
    showThree();
    return true;
  };
  const comeBack = async () => {
    if (!await showAsked()) await restart();
  };

  /** What was sent goes first, then what is planned for this week, then the offers. */
  const choose = async () => {
    if (askedBefore()?.isSent) {
      await comeBack();
      return;
    }
    const swaps = await get('/today/swaps');
    if (!swaps.length && !day.meal) {
      await comeBack();
      return;
    }
    isOffering = true;
    offerAgain = choose;
    draw( otherTimes(),
      swapChoice({ swaps, planned: day.meal, pick: swap, hurry: day.meal && !day.cooked_on && (() => late()), others, leave: leave() }),
      urgentLines());
  };
  const others = async () => {
    await comeBack();
    scrollTo(0, 0);
  };
  /** Something quick instead of the planned dinner, or `instead` that they agreed with. */
  const late = async (instead) => {
    const { isDone, nearest } = await hurry(day, instead);
    if (isDone) {
      await load();
      await showDay();
      lookAtReplaced();
    } else {
      draw( otherTimes(), nothingQuick({
        nearest, agree: ({ id }) => late({ meal: id }), callOff: () => late('nobody'), others, leave: leave(),
      }));
      scrollTo(0, 0);
    }
  };
  const swap = async (other) => {
    await showChange(await swapTonight(day, other));
    lookAtReplaced();
  };

  const chooseAnother = async () => {
    await choose();
    scrollTo(0, 0);
  };

  const showDay = async () => {
    if (day.meal) await showPlanned();
    else if (day.who === 'nobody') showNobody();
    else if (count === 0) draw( firstSteps());
    else await choose();
  };

  /** The other phone may have changed the plan. Only another dish is read from the top. */
  const redrawDay = async () => {
    const shown = day.meal?.id;
    await load();
    await showDay();
    if (day.meal?.id !== shown) scrollTo(0, 0);
  };

  // Only a dinner that is shown as decided. Nobody is taken away from an offer.
  const isStill = (revision) => body.isConnected && !isOffering && day.revision === revision
    && !document.querySelector('dialog[open]') && !hasUnsavedInput();
  lookAgain = async () => {
    const { revision } = day;
    if (!isStill(revision)) return;
    try {
      await sendWaiting();
      const { day: now, freezer: frozenNow } = await get('/today');
      const isSame = now.revision === revision && now.again === day.again
        && (!now.meal || JSON.stringify(await get(recipeOf(now))) === JSON.stringify(recipe))
        && await isAllTrue();
      if (isStill(revision)) freezer.draw(frozenNow);
      if (isSame || !isStill(revision)) return;
      await redrawDay();
    } catch (error) {
      // Without a connection it stays as it is.
      if (!(error instanceof ApiError)) throw error;
    }
  };

  if (!day.meal) dropEvening();
  noteWaiting(waiting);
  // The answer of the other one is about the offers, not about the planned dinner.
  if (!askedBefore()?.isSent || !await showAsked()) await showDay();

  return h('section', {}, dateLine(today), body);
}

/** The other evening of a dish that is cooked today. */
const againOn = (date, today) => (date === addDays(today, 1) ? 'i\u00a0na zítra' : alsoOn(date));
/** The dinner of today was cooked on that day before. */
const againFrom = (date, today) => `${date === addDays(today, -1) ? 'z\u00a0včerejška' : fromDay(date)}, stačí ohřát`;

const dateLine = (today) => h('p', { class: 'date' }, `${weekday(today)} ${dayMonth(today)}`);

/**
 * The same without a connection: the dinner as this phone last saw it and the dish that
 * is being cooked. Null when there is neither. `retry` tries to connect again.
 */
export function tonightOffline(retry) {
  const today = todayHere();
  const { who, recipe, cooked } = knownEvening(today) ?? {};
  const dish = startedDish();
  if (!recipe && !dish) return null;
  const isOther = dish && dish.meal !== recipe?.id;
  return h('section', {},
    dateLine(today),
    h('p', { class: 'reminder' }, recipe ? 'Bez spojení. Takhle vypadal dnešek naposledy.' : 'Bez spojení.'),
    isOther && [h('h2', {}, tied(dish.recipe.name)), goOnLink(dish)],
    recipe && [
      h('div', { class: 'plate' },
        h('h1', {}, tied(recipe.name)),
        h('p', { class: 'meta' }, dotted(forWhom(who), portions(recipe.portions), cooked ? 'stačí ohřát' : minutes(recipe.minutes))),
        recipe.missing?.length > 0 && h('p', { class: 'meta' }, `Chybí: ${fewNames(recipe.missing, 3)}`)),
      !cooked && cookLink(recipe, who, today),
    ],
    h('div', { class: 'quiet' },
      h('button', { class: 'button', onclick: retry }, 'Zkusit znovu'),
      h('a', { class: 'button', href: '#/nakup' }, 'Otevřít nákup')),
    recipe && !cooked && recipeBody(recipe));
}

/** Answers to the question about food at home. */
function homeOptions(foods, hasTips) {
  const marked = foods.filter((food) => food.use_up).map((food) => food.name);
  return [
    ...(marked.length ? [['use_up', `Hlavně spotřebovat: ${fewNames(marked, 3)}`]] : []),
    ...(foods.length ? [['yes', 'Ano']] : []), ['no', 'Nemusí být'],
    ...(hasTips ? [['new', 'Nemusí, klidně i\u00a0něco nového']] : []),
  ];
}

const firstSteps = () => h('div', {},
  h('h1', {}, 'Co doma vaříte?'),
  h('p', {}, 'Vybírá se jen z vašich jídel. Pro začátek stačí názvy, recepty se dají doplnit později.'),
  h('div', { class: 'actions' },
    h('a', { class: 'button primary', href: '#/jidla/seznam' }, 'Zapsat jídla')));
