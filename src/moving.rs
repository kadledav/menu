//! A planned dinner goes to another day. When there is one already, the two
//! change places.

use jiff::civil::Date;
use serde::Deserialize;

use crate::dates::monday_of;
use crate::error::AppError;
use crate::planner::{find, refuse_past, revision};
use crate::shopping;
use crate::store::{PlanDay, Store, Who};

/// A day as the page showed it.
#[derive(Debug, Clone, Copy, Deserialize)]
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
/// it any more. The food bought for it goes with it. To be run atomically.
///
/// Who eats, and for how many it is cooked, belongs to the evening, not to the
/// meal. Only where nothing is said about the evening, or nobody was going to
/// cook, the people come with the dinner.
pub fn move_dinner(store: &Store, wish: &Move, today: Date) -> Result<(), AppError> {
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
            "Jídelníček mezitím změnil někdo jiný, proto se nic nepřesunulo. Teď vidíš, co platí.",
        ));
    };
    let replaced = target.and_then(|day| day.meal_id);
    if wish.nobody_cooks && replaced.is_some() {
        return Err(AppError::invalid("Ten den už je naplánovaná jiná večeře."));
    }

    if monday_of(from.date) != monday_of(to.date) {
        shopping::take_along(store, from.date, today)?;
        shopping::take_along(store, to.date, today)?;
    }
    let evening = target.filter(|day| day.who != Who::Nobody);
    let people = evening.unwrap_or(source);
    store.set_day(&PlanDay {
        date: to.date,
        who: people.who,
        meal_id: source.meal_id,
        revision: to.revision,
        portions: people.portions,
    })?;
    store.set_day(&PlanDay {
        date: from.date,
        who: if wish.nobody_cooks {
            Who::Nobody
        } else {
            source.who
        },
        meal_id: replaced,
        revision: from.revision,
        portions: source
            .portions
            .filter(|_| evening.is_some() && !wish.nobody_cooks),
    })
}

#[cfg(test)]
mod tests;
