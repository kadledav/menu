//! What dinners took of the baskets, and food that comes back because nobody cooked: to
//! the basket it was taken from while that is there, else to the kitchen.

use std::collections::HashSet;

use jiff::ToSpan;
use jiff::civil::Date;

use super::{
    Wanted, add_up, days_of, is_any_bought_by, put_home, settle_as, sum, supply_of, ticked,
};
use crate::amounts::{Amounts, add, common, less};
use crate::dates::monday_of;
use crate::error::AppError;
use crate::need::{Need, is_sold, needs_of};
use crate::stock::{self, Stock};
use crate::store::{Eaten, Part, Store, Tick};
use crate::supply::{SOME, Supply};

/// How long it is known what a dinner took. The phone may tell late that nobody cooked,
/// but food does not wait for longer.
const REMEMBERED_DAYS: i64 = 14;

/// Notes what each of these dinners took of a basket.
pub(super) fn note(store: &Store, tick: &Tick, eaten: &[&Wanted]) -> Result<(), AppError> {
    let mut left = tick.amounts.clone();
    for day in days_of(eaten) {
        let of_day = eaten.iter().filter(|wanted| wanted.need.date == day);
        let asked = sum(of_day.map(|wanted| wanted.basket()));
        let mut amounts = less(&asked, &less(&asked, &left));
        amounts.retain(|unit, _| tick.amounts.contains_key(unit));
        left = less(&left, &amounts);
        store.add_eaten(&taken_of(tick, day, amounts))?;
    }
    Ok(())
}

/// The dinner of this day took so much of a basket.
fn taken_of(tick: &Tick, day: Date, amounts: Amounts) -> Eaten {
    Eaten {
        day,
        key: tick.key.clone(),
        name: tick.name.clone(),
        week: Some(tick.week),
        part: Part {
            supply: Supply {
                dinners: 0,
                amounts,
                measured: 1,
            },
            kept: Vec::new(),
            until: tick
                .last_dinner
                .unwrap_or_else(|| tick.week.saturating_add(6.days())),
            use_up: false,
            frozen: false,
            gone: false,
            lacked: Amounts::new(),
        },
    }
}

/// Is it known still what the dinner of that day took?
pub fn is_remembered(day: Date, today: Date) -> bool {
    day >= oldest(today)
}

fn oldest(today: Date) -> Date {
    today.saturating_sub(REMEMBERED_DAYS.days())
}

pub(super) fn forget_old(store: &Store, today: Date) -> Result<(), AppError> {
    let day = oldest(today);
    store.forget_uncooked_before(day)?;
    // One that went without may have had what a later dinner gives back in two weeks.
    store.forget_eaten_before(day, oldest(day))
}

/// The dinner of a past day was not cooked, so what it took is there again. Returns the
/// keys of those foods. To be called when all that is here is settled.
pub fn give_back(store: &Store, day: Date, today: Date) -> Result<HashSet<String>, AppError> {
    let mut keys = HashSet::new();
    let eaten = store.eaten_on(day)?.into_iter();
    for mut eaten in eaten.filter(|eaten| !eaten.part.gone) {
        if is_only_lacked(&eaten.part) || is_all_for_others(store, &mut eaten)? {
            continue;
        }
        let is_returned = match basket_of(store, &eaten)? {
            Some(tick) => into_basket(store, tick, &eaten.part, today)?,
            None => stock::give_back(store, &at_home(&eaten), today)?,
        };
        if is_returned {
            keys.insert(eaten.key.clone());
        }
    }
    store.forget_eaten_on(day)?;
    // Nobody looks into the basket of a week that is over.
    let weeks: HashSet<Date> = store.ticks()?.iter().map(|tick| tick.week).collect();
    for week in weeks {
        if week <= day && week.saturating_add(7.days()) <= today {
            put_home(store, week, today, &keys)?;
        }
    }
    Ok(keys)
}

/// Does it say only what a dinner went without? A spoon that was to come along was not there
/// either.
fn is_only_lacked(part: &Part) -> bool {
    let is_any_bought = part.supply.amounts.keys().any(|unit| is_sold(unit));
    let is_any = part.supply.dinners > 0 || is_any_bought || !part.kept.is_empty();
    !part.lacked.is_empty() && !is_any
}

/// Another dinner that went without had this instead, as nobody bought what it was thought to
/// be cooked from, unless this was bought after it. Tells whether nothing is left to come back.
fn is_all_for_others(store: &Store, eaten: &mut Eaten) -> Result<bool, AppError> {
    let mut is_any_taken = false;
    let basket = basket_of(store, eaten)?;
    for mut other in store.lacked(&eaten.key)? {
        if let Some(tick) = &basket
            && !is_any_bought_by(store, tick, other.day)?
        {
            continue;
        }
        let amounts = &mut eaten.part.supply.amounts;
        let part = common(amounts, &other.part.lacked);
        if other.day == eaten.day || part.is_empty() {
            continue;
        }
        is_any_taken = true;
        *amounts = less(amounts, &part);
        other.part.lacked = less(&other.part.lacked, &part);
        store.add_eaten(&other)?;
        let mut taken = eaten.clone();
        taken.day = other.day;
        taken.part.kept = Vec::new();
        taken.part.lacked = Amounts::new();
        taken.part.supply.amounts = part;
        add_eaten(store, taken)?;
    }
    let amounts = &eaten.part.supply.amounts;
    Ok(is_any_taken && eaten.part.kept.is_empty() && !amounts.keys().any(|unit| is_sold(unit)))
}

/// Notes what a dinner took of a food, maybe on top of what it had from there before.
fn add_eaten(store: &Store, mut taken: Eaten) -> Result<(), AppError> {
    let known = store.eaten_on(taken.day)?.into_iter();
    let mut same = known.filter(|it| it.key == taken.key && it.week == taken.week);
    if let Some(mut before) = same.next() {
        before.part.supply.add(&taken.part.supply);
        add(&mut before.part.lacked, &taken.part.lacked);
        taken = before;
    }
    store.add_eaten(&taken)
}

/// The dinner of a past day, `day`, is in the plan again: it takes its food from what is
/// there now, as it did when it was cooked. What is short for others then is to be bought.
/// To be called when all that is here is settled.
pub fn eat(store: &Store, day: Date, today: Date) -> Result<(), AppError> {
    store.count_food_from(today, day)?;
    let mut plan = store.plan()?;
    // The others of the last days took theirs already.
    plan.retain(|other| other.date == day || other.date >= today);
    let stock = Stock::planned(store, &plan)?;
    settle_as(store, &stock, today)?;
    store.count_food_from(day, today)?;
    for need in needs_of(store, plan.iter().filter(|other| other.date == day))? {
        if let Some(lacks) = stock.share(&need).lacks {
            take_from_others(store, &need, lacks)?;
            // And what another one had in its place was never there twice.
            store.forget_eaten(&need.key)?;
        }
    }
    Ok(())
}

/// A basket that somebody took ticks back from.
pub(super) struct Unticked {
    /// What was in it before that and after it.
    pub before: Amounts,
    pub after: Amounts,
    /// How much those ticks were, when anybody knows, and how much those that are left.
    pub taken: Option<Amounts>,
    pub left: Amounts,
}

impl Unticked {
    /// How much of what dinners took of the basket nobody bought. Not what they took of the
    /// ticks that are left, or of what was there and is put away.
    fn never_bought(&self, eaten: &Amounts) -> Amounts {
        let of_the_rest = less(&self.left, &self.after);
        let of_taken = less(eaten, &of_the_rest);
        match &self.taken {
            Some(taken) => {
                // Counted again without the dinners of other weeks there may be more left.
                let gone = add_up(taken, &less(&self.after, &self.before));
                common(&of_taken, &less(&gone, &less(&self.before, &self.after)))
            }
            None => of_taken,
        }
    }
}

/// Dinners of the past that took what nobody bought had it from what else is there, or went
/// without. Which of these nobody tells, so the list may ask for some of it once too often,
/// but forgets nothing. `eaten` is what they took of the basket, the last one first. To be
/// called when all that is here is settled.
pub(super) fn take_elsewhere(
    store: &Store,
    unticked: &Unticked,
    eaten: Vec<Eaten>,
    today: Date,
) -> Result<(), AppError> {
    let all = sum(eaten.iter().map(|eaten| eaten.part.supply.amounts.clone()));
    let mut unbought = unticked.never_bought(&all);
    unbought.retain(|unit, _| is_sold(unit));
    for mut eaten in eaten {
        let amounts = &mut eaten.part.supply.amounts;
        let part = common(amounts, &unbought);
        unbought = less(&unbought, &part);
        *amounts = less(amounts, &part);
        if !part.is_empty() {
            let need = Need::of_food(eaten.day, &eaten.key, part);
            store.count_food_from(today, need.date)?;
            let stock = Stock::for_only(store, &need)?;
            settle_as(store, &stock, today)?;
            store.count_food_from(need.date, today)?;
            if let Some(lacks) = stock.share(&need).lacks {
                let lacked = take_from_others(store, &need, lacks)?;
                add(&mut eaten.part.lacked, &lacked);
            }
        }
        // The rest was bought, so it comes back when it turns out that nobody cooked.
        let is_bought = eaten.part.supply.amounts.keys().any(|unit| is_sold(unit));
        if is_bought || !eaten.part.lacked.is_empty() {
            add_eaten(store, eaten)?;
        }
    }
    Ok(())
}

/// Takes what a dinner of the past lacks from what is ticked for other weeks, the later
/// ones first: by itself it takes from none, but what was ticked for another one is there in
/// its place. What was bought by that day goes before what was ticked later: maybe somebody
/// only told late of that, so it is rather asked for again. Returns what it goes without.
fn take_from_others(store: &Store, need: &Need, mut lacks: Amounts) -> Result<Amounts, AppError> {
    let monday = monday_of(need.date);
    let mut ticks = store.ticks()?;
    ticks.retain(|tick| tick.key == need.key && tick.week != monday);
    ticks.sort_unstable_by_key(|tick| (tick.week < monday, tick.week));
    let mut late = HashSet::new();
    for tick in &ticks {
        if !is_any_bought_by(store, tick, need.date)? {
            late.insert(tick.week);
        }
    }
    ticks.sort_by_key(|tick| late.contains(&tick.week));
    for mut tick in ticks {
        let rest = less(&lacks, &tick.amounts);
        let taken = taken_of(&tick, need.date, less(&lacks, &rest));
        if !taken.part.supply.amounts.is_empty() {
            add_eaten(store, taken)?;
        }
        for (unit, amount) in &lacks {
            if let Some(left) = tick.amounts.get_mut(unit) {
                *left = (*left - amount).max(0.0);
            }
        }
        tick.dinners = tick.dinners.map(|dinners| dinners.saturating_sub(1));
        store.set_tick(&tick)?;
        lacks = rest;
        if lacks.is_empty() {
            break;
        }
    }
    Ok(lacks)
}

fn basket_of(store: &Store, eaten: &Eaten) -> Result<Option<Tick>, AppError> {
    match eaten.week {
        Some(week) => ticked(store, week, &eaten.key),
        None => Ok(None),
    }
}

/// As food from a basket counts in the kitchen.
fn at_home(eaten: &Eaten) -> Eaten {
    let mut eaten = eaten.clone();
    if eaten.week.is_some() {
        eaten.part.supply.amounts = counted(&eaten.part.supply.amounts);
    }
    eaten
}

fn counted(amounts: &Amounts) -> Amounts {
    let mut counted = amounts.clone();
    counted.retain(|unit, _| is_sold(unit));
    if counted.is_empty() {
        counted.insert(SOME.to_owned(), 1.0);
    }
    counted
}

fn into_basket(store: &Store, mut tick: Tick, part: &Part, today: Date) -> Result<bool, AppError> {
    let is_any_left = !supply_of(&tick, &[]).is_used_up();
    let food = (tick.key.as_str(), tick.name.as_str());
    if is_any_left && stock::is_too_old(&store.placements()?, food, part.until, today) {
        // Nobody takes the old meat for the new one.
        return Ok(false);
    }
    for (unit, amount) in &part.supply.amounts {
        *tick.amounts.entry(unit.clone()).or_default() += amount;
    }
    tick.dinners = tick.dinners.map(|dinners| dinners.saturating_add(1));
    let last = tick.last_dinner.filter(|_| is_any_left);
    tick.last_dinner = last.max(Some(part.until));
    tick.since = today;
    store.set_tick(&tick)?;
    Ok(true)
}
