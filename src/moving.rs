//! A planned dinner goes to another day. When there is one already, the two
//! change places.

use jiff::ToSpan;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::dates::monday_of;
use crate::error::AppError;
use crate::meatless::clash;
use crate::planner::{DayChange, change_day, find, is_free, refuse_past, revision};
use crate::shopping;
use crate::store::{PlanDay, Store, Twice, Who};
use crate::twice;

/// A day as the page showed it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shown {
    pub date: Date,
    pub revision: i64,
}

#[derive(Debug, Deserialize)]
pub struct Move {
    pub from: Shown,
    pub to: Shown,
    /// Nobody cooks on the day it leaves; otherwise that waits for another
    /// dinner.
    #[serde(default)]
    pub nobody_cooks: bool,
}

/// Moves the dinner, or nothing when either of the days is not as the page showed
/// it any more. The food bought for it goes with it, and so does the other evening of a
/// dish that is cooked for two. To be run atomically.
///
/// Who eats, and for how many it is cooked, belongs to the evening, not to the
/// meal. Only where nothing is said about the evening, or nobody was going to
/// cook, the people come with the dinner.
pub fn move_dinner(store: &Store, wish: &Move, today: Date) -> Result<(), AppError> {
    move_apart(store, wish, &[], today)
}

/// The same when something else is about to happen to the `reserved` days: no other
/// evening goes there.
pub fn move_apart(
    store: &Store,
    wish: &Move,
    reserved: &[Date],
    today: Date,
) -> Result<(), AppError> {
    let Move { from, to, .. } = wish;
    refuse_past(from.date.min(to.date), today)?;
    if from.date == to.date {
        return Err(AppError::invalid("Večeře už na tenhle den naplánovaná je."));
    }
    let plan = store.plan()?;
    let is_as_shown = |day: &Shown| day.revision == revision(find(&plan, day.date));
    let source = find(&plan, from.date).filter(|day| day.meal_id.is_some());
    let target = find(&plan, to.date);
    let (true, true, Some(source)) = (is_as_shown(from), is_as_shown(to), source) else {
        return Err(AppError::conflict(
            "Jídelníček mezitím změnil někdo jiný, proto se nic nepřesunulo. Teď vidíte, co platí.",
        ));
    };
    if wish.nobody_cooks && target.is_some_and(|day| day.meal_id.is_some()) {
        return Err(AppError::invalid("Ten den už je naplánovaná jiná večeře."));
    }
    twice::refuse_wrong_evening(source, to.date)?;

    exchange(store, from.date, to.date, wish.nobody_cooks, today)?;
    twice::follow(store, (source, target), to.date, reserved, today)
}

/// The dinners of two days change places, or the only one goes to the other day. When
/// one of them is cooked for another evening as well, or was cooked before, it still is.
/// `nobody_cooks` on the day it leaves, when that says so.
pub fn exchange(
    store: &Store,
    from: Date,
    to: Date,
    nobody_cooks: bool,
    today: Date,
) -> Result<(), AppError> {
    let plan = store.plan()?;
    let Some(source) = find(&plan, from).filter(|day| day.meal_id.is_some()) else {
        return Ok(());
    };
    let target = find(&plan, to);
    let place = |date: Date| match date {
        date if date == from => to,
        date if date == to => from,
        date => date,
    };
    let moved = |twice: Twice| match twice {
        Twice::Again(cooked) => Twice::Again(place(cooked)),
        twice => twice,
    };
    let dinner = PlanDay {
        twice: moved(source.twice),
        ..*source
    };
    let is_evening = bring(store, &dinner, to, target, today)?;
    store.set_day(&PlanDay {
        date: from,
        who: if nobody_cooks {
            Who::Nobody
        } else {
            source.who
        },
        meal_id: target.and_then(|day| day.meal_id),
        revision: source.revision,
        portions: source.portions.filter(|_| is_evening && !nobody_cooks),
        twice: target.map_or(Twice::No, |day| moved(day.twice)),
    })?;
    for other in plan.iter().filter(|day| ![from, to].contains(&day.date)) {
        if moved(other.twice) != other.twice {
            store.set_day(&PlanDay {
                twice: moved(other.twice),
                ..*other
            })?;
        }
    }
    Ok(())
}

/// Plans `dinner` for the day `to`, now planned as `target`, and with it goes what they
/// have for it. The day it leaves is up to whoever calls. Tells whether something was said
/// about the people of that evening.
pub fn bring(
    store: &Store,
    dinner: &PlanDay,
    to: Date,
    target: Option<&PlanDay>,
    today: Date,
) -> Result<bool, AppError> {
    shopping::take_along(store, dinner.date, to, today)?;
    let evening = target.filter(|day| day.who != Who::Nobody);
    let people = evening.unwrap_or(dinner);
    store.set_day(&PlanDay {
        date: to,
        who: people.who,
        meal_id: dinner.meal_id,
        revision: revision(target),
        portions: people.portions,
        twice: dinner.twice,
    })?;
    Ok(evening.is_some())
}

/// The dinner of today makes way for another one: it goes to the next free day of this week,
/// or away when there is none. One for two evenings is cooked on the second of them at the
/// latest, and that one moves on when there is a free day for it. One that was cooked before
/// goes only where it is still good.
///
/// Whoever was to eat today still does, and as many of them, whatever comes instead.
pub fn make_way(store: &Store, today: Date) -> Result<(), AppError> {
    let plan = store.plan()?;
    let Some(day) = find(&plan, today).filter(|day| day.meal_id.is_some()) else {
        return Ok(());
    };
    let again = match day.twice {
        Twice::Cooked { again, .. } => again,
        Twice::No | Twice::Again(_) => None,
    };
    let free = free_days(&plan, today).filter(|date| twice::is_good_on(day, *date));
    let free = best_for(store, day, free.collect())?;
    let Some(to) = free.into_iter().chain(again).min() else {
        let change = DayChange {
            who: day.who,
            meal_id: None,
            revision: day.revision,
            portions: day.portions,
        };
        return change_day(store, today, &change, today).map(|_| ());
    };
    let shown = |date: Date| Shown {
        date,
        revision: revision(find(&plan, date)),
    };
    let away = Move {
        from: shown(today),
        to: shown(to),
        nobody_cooks: false,
    };
    // No other dinner makes way for the second evening.
    let taken = plan
        .iter()
        .filter(|day| day.date > today && day.meal_id.is_some())
        .map(|day| day.date)
        .chain([today]);
    move_apart(store, &away, &taken.collect::<Vec<_>>(), today)?;
    match find(&store.plan()?, today) {
        Some(left) if left.meal_id.is_none() => store.set_day(&PlanDay {
            who: day.who,
            portions: day.portions,
            ..*left
        }),
        _ => Ok(()),
    }
}

/// The next days of this week that wait for a dinner.
fn free_days(plan: &[PlanDay], today: Date) -> impl Iterator<Item = Date> {
    (1..7)
        .map(move |days| today.saturating_add(days.days()))
        .take_while(move |date| monday_of(*date) == monday_of(today))
        .filter(|date| is_free(plan, *date))
}

/// The first of these days, or the first when the dinner is no meat for an evening without
/// it, when there is any.
fn best_for(store: &Store, dinner: &PlanDay, days: Vec<Date>) -> Result<Option<Date>, AppError> {
    let Some(id) = dinner.meal_id else {
        return Ok(None);
    };
    let meal = store.meal(id)?;
    for date in &days {
        if clash(store, &meal, *date)?.is_none() {
            return Ok(Some(*date));
        }
    }
    Ok(days.first().copied())
}

#[cfg(test)]
mod tests;
