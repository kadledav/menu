//! A dish cooked once for two evenings: a goulash is eaten the next evening, too. Only the
//! day it is cooked needs anything, for both. This module says which evening may be the
//! other one and what becomes of it when the plan changes.

use jiff::ToSpan;
use jiff::civil::Date;
use serde::Deserialize;

use crate::dates::days_between;
use crate::error::AppError;
use crate::moving::{Move, Shown, exchange, make_way, move_apart};
use crate::planner::{eaters, find, is_free, portions_kept, refuse_past, revision};
use crate::store::{Meal, PlanDay, Store, Twice};
use crate::text::fold;

/// Cooked food is eaten at most so many days later.
const KEEPS_DAYS: i32 = 3;
/// What takes so many minutes is worth cooking for two evenings.
const LONG_MINUTES: u32 = 60;
/// The least for a soup or a stew.
const STEW_MINUTES: u32 = 30;
/// Beginnings of words, folded, in the names of dishes that are as good the next day.
const STEWS: [&str; 15] = [
    "polevk", "vyvar", "gulas", "borsc", "chilli", "chili", "ragu", "kari", "curry", "segedin",
    "svickov", "rajsk", "paprice", "omack", "leco",
];
/// Those that are no good the next day.
const FRESH_ONLY: [&str; 19] = [
    "salat",
    "smazen",
    "rizek",
    "rizky",
    "rizecky",
    "sushi",
    "hranolk",
    "tatar",
    "carpacci",
    "burger",
    "hamburger",
    "toast",
    "omelet",
    "michan",
    "steak",
    "krevet",
    "palacink",
    "pizz",
    "ovocn",
];

/// Cook the dinner of one day for the next evening as well.
#[derive(Debug, Deserialize)]
pub struct Wish {
    pub cooked: Shown,
    pub again: Shown,
    /// A day without a dinner, where the one of the other evening goes. Without it that one
    /// is dropped.
    #[serde(default)]
    pub other_to: Option<Shown>,
}

/// To be run atomically. The next evening eats who usually does, or whoever somebody said.
pub fn cook_twice(store: &Store, wish: &Wish, today: Date) -> Result<(), AppError> {
    let (cooked, again) = (wish.cooked.date, wish.again.date);
    refuse_past(cooked, today)?;
    if days_between(cooked, again) != 1 {
        return Err(AppError::invalid("Uvařit navíc jde jen na další večer."));
    }
    let plan = store.plan()?;
    let is_as_shown = |day: &Shown| day.revision == revision(find(&plan, day.date));
    let is_dinner = |day: &&PlanDay| day.meal_id.is_some() && day.twice == Twice::No;
    let dinner = find(&plan, cooked).filter(is_dinner);
    let (true, true, Some(dinner)) = (is_as_shown(&wish.cooked), is_as_shown(&wish.again), dinner)
    else {
        return Err(changed_meanwhile());
    };
    if let Some(to) = wish.other_to {
        if !is_free(&plan, to.date) {
            return Err(changed_meanwhile());
        }
        let other = Move {
            from: wish.again,
            to,
            nobody_cooks: false,
        };
        move_apart(store, &other, &[cooked, again], today)?;
    }
    let plan = store.plan()?;
    let evening = find(&plan, again);
    let who = eaters(store, &plan, again)?;
    store.set_day(&PlanDay {
        date: again,
        who,
        meal_id: dinner.meal_id,
        revision: revision(evening),
        portions: portions_kept(evening, who),
        twice: Twice::Again(cooked),
    })
}

/// Cook the dinner of one day for that evening only. It says which other evening the page
/// showed, so that no dinner somebody planned there since goes away.
#[derive(Debug, Deserialize)]
pub struct Once {
    pub cooked: Shown,
    pub again: Date,
}

/// To be run atomically. The other evening has no dinner then.
pub fn cook_once(store: &Store, wish: &Once, today: Date) -> Result<(), AppError> {
    refuse_past(wish.again, today)?;
    let plan = store.plan()?;
    let is_as_shown = wish.cooked.revision == revision(find(&plan, wish.cooked.date));
    let is_its = |day: &&PlanDay| day.twice == Twice::Again(wish.cooked.date);
    match find(&plan, wish.again).filter(is_its) {
        Some(evening) if is_as_shown => drop_evening(store, evening),
        _ => Err(changed_meanwhile()),
    }
}

/// Some of a dinner of the past was left, and tonight they eat the rest.
#[derive(Debug, Deserialize)]
pub struct Rest {
    pub cooked: Date,
    pub meal_id: i64,
    /// Today as the page showed it. Its dinner makes way.
    pub on: Shown,
}

/// To be run atomically. It was cooked for those who ate then, so nothing more is taken from
/// what is at home.
pub fn eat_rest(store: &Store, wish: &Rest, today: Date) -> Result<(), AppError> {
    let on = wish.on;
    refuse_past(on.date, today)?;
    if on.date != today || !is_in_time(wish.cooked, today) {
        return Err(AppError::invalid(
            "Dojídat se dá jen dnes a do tří dnů po vaření.",
        ));
    }
    let plan = store.plan()?;
    let is_left = |day: &&PlanDay| has_rest(day) && day.meal_id == Some(wish.meal_id);
    let dinner = find(&plan, wish.cooked).filter(is_left);
    let (Some(dinner), true) = (dinner, on.revision == revision(find(&plan, today))) else {
        return Err(changed_meanwhile());
    };
    store.note_cooked_for(wish.cooked, store.settings()?.portions_on(dinner))?;
    make_way(store, today)?;
    let plan = store.plan()?;
    let evening = find(&plan, today);
    let who = eaters(store, &plan, today)?;
    store.set_day(&PlanDay {
        date: today,
        who,
        meal_id: dinner.meal_id,
        revision: revision(evening),
        portions: portions_kept(evening, who),
        twice: Twice::Again(wish.cooked),
    })
}

/// Could some of this dinner of the past be left for another evening? Not when it has one
/// already, or was that one itself.
pub fn has_rest(dinner: &PlanDay) -> bool {
    match dinner.twice {
        Twice::No | Twice::Cooked { again: None, .. } => true,
        Twice::Cooked { .. } | Twice::Again(_) => false,
    }
}

fn changed_meanwhile() -> AppError {
    AppError::conflict(
        "Jídelníček mezitím změnil někdo jiný, proto se nic nezměnilo. Teď vidíte, co platí.",
    )
}

/// The last evening that a dish cooked on that day is good for.
pub fn good_until(cooked: Date) -> Date {
    cooked.saturating_add(KEEPS_DAYS.days())
}

/// Is that evening late enough for a dish cooked on that day, and early enough?
pub fn is_in_time(cooked: Date, evening: Date) -> bool {
    (1..=KEEPS_DAYS).contains(&days_between(cooked, evening))
}

/// A dinner that was cooked before goes only to an evening that it is good for.
pub fn refuse_wrong_evening(dinner: &PlanDay, to: Date) -> Result<(), AppError> {
    match is_good_on(dinner, to) {
        true => Ok(()),
        false => Err(AppError::invalid(
            "Uvařené jídlo jde dát jen na jeden ze tří dnů po vaření.",
        )),
    }
}

/// Only what was cooked before does not wait for any evening.
pub fn is_good_on(dinner: &PlanDay, evening: Date) -> bool {
    match dinner.twice {
        Twice::Again(cooked) => is_in_time(cooked, evening),
        Twice::No | Twice::Cooked { .. } => true,
    }
}

/// The dinners `source` and `target`, as they were, just changed places: the first one is
/// on the day `to` now. The other evenings of theirs follow, at best to the very next
/// evening. One that has nowhere to go is dropped. None goes to the `reserved` days.
pub fn follow(
    store: &Store,
    (source, target): (&PlanDay, Option<&PlanDay>),
    to: Date,
    reserved: &[Date],
    today: Date,
) -> Result<(), AppError> {
    let moved = [source.date, to];
    let again = |day: &PlanDay| match day.twice {
        Twice::Cooked { again, .. } => again.filter(|date| !moved.contains(date)),
        Twice::No | Twice::Again(_) => None,
    };
    let plan = store.plan()?;
    // The evening `one` of the dish that is cooked on that day now.
    let draw_near = |one: Date, cooked: Date| {
        let next = cooked.saturating_add(1.day());
        if one != next && next >= today && is_free(&plan, next) && !reserved.contains(&next) {
            exchange(store, one, next, false, today)?;
        }
        Ok::<_, AppError>(())
    };
    match (again(source), target.and_then(again)) {
        (Some(one), Some(other)) => exchange(store, one, other, false, today)?,
        (Some(one), None) => draw_near(one, to)?,
        (None, Some(other)) => draw_near(other, source.date)?,
        (None, None) => {}
    }

    loop {
        let plan = store.plan()?;
        let mut ahead = plan.iter().filter(|day| day.date >= today);
        let lost = ahead.find_map(|day| match day.twice {
            Twice::Again(cooked) if !is_in_time(cooked, day.date) => Some((day, cooked)),
            _ => None,
        });
        let Some((day, cooked)) = lost else {
            return Ok(());
        };
        let is_open = |date: &Date| *date >= today && !reserved.contains(date);
        let mut evenings = (1..=KEEPS_DAYS).map(|days| cooked.saturating_add(days.days()));
        let free = evenings.find(|date| is_open(date) && is_free(&plan, *date));
        // Whoever moves a dish means both evenings, so another dinner makes way.
        let next = Some(cooked.saturating_add(1.day())).filter(|next| {
            let other = find(&plan, *next);
            moved.contains(&cooked)
                && !moved.contains(next)
                && is_open(next)
                && other.is_some_and(|day| day.meal_id.is_some() && day.twice == Twice::No)
        });
        match free.or(next) {
            Some(evening) => exchange(store, day.date, evening, false, today)?,
            None => drop_evening(store, day)?,
        }
    }
}

/// Whatever changed the plan: nobody eats again what is not cooked any more. That evening
/// has no dinner then.
pub fn mend(store: &Store, today: Date) -> Result<(), AppError> {
    let plan = store.plan()?;
    for day in plan.iter().filter(|day| day.date >= today) {
        let Twice::Again(cooked) = day.twice else {
            continue;
        };
        let is_it = |first: &PlanDay| match first.twice {
            Twice::Cooked { again, .. } => again == Some(day.date),
            Twice::No | Twice::Again(_) => false,
        };
        if !find(&plan, cooked).is_some_and(is_it) || !is_in_time(cooked, day.date) {
            drop_evening(store, day)?;
        }
    }
    Ok(())
}

/// The dish of that day was not cooked, so there is none for the other evening either, not
/// even for one that is over. Answers how that one was planned.
pub fn drop_second(store: &Store, cooked: Date) -> Result<Option<PlanDay>, AppError> {
    let plan = store.plan()?;
    let second = plan.iter().find(|day| day.twice == Twice::Again(cooked));
    second.map_or(Ok(()), |day| drop_evening(store, day))?;
    Ok(second.copied())
}

fn drop_evening(store: &Store, day: &PlanDay) -> Result<(), AppError> {
    store.set_day(&PlanDay {
        meal_id: None,
        twice: Twice::No,
        ..*day
    })
}

/// Writes down for how many the dishes of the past were cooked, before the plan changes:
/// the other evening may still get something else.
pub fn note_cooked(store: &Store, today: Date) -> Result<(), AppError> {
    let settings = store.settings()?;
    let plan = store.plan()?;
    for day in plan.iter().filter(|day| day.date < today) {
        if let Twice::Cooked { again: Some(_), .. } = day.twice {
            store.note_cooked_for(day.date, settings.portions_on(day))?;
        }
    }
    Ok(())
}

/// Is it a dish that a household would cook for two evenings, long to cook and as good the
/// next day? Only then the app speaks of it by itself.
pub fn is_worth_it(meal: &Meal) -> bool {
    let name = fold(&meal.data.name);
    let group = meal.traits.group.as_deref().map(fold).unwrap_or_default();
    let is_any = |beginnings: &[&str]| {
        let words = name.split_whitespace().chain(group.split_whitespace());
        let mut words = words.map(|word| word.trim_start_matches(|c: char| !c.is_alphanumeric()));
        words.any(|word| beginnings.iter().any(|start| word.starts_with(start)))
    };
    let least = if is_any(&STEWS) {
        STEW_MINUTES
    } else {
        LONG_MINUTES
    };
    !is_any(&FRESH_ONLY) && meal.data.minutes.is_some_and(|minutes| minutes >= least)
}

#[cfg(test)]
mod tests;
