//! Every change of the plan goes through here: it leaves the plan sound, and says what the
//! days were before it, for whoever takes it back.

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::planner::{eaters, find, refuse_past, revision};
use crate::shopping;
use crate::store::{PlanDay, Store, Twice, Who};
use crate::{leftover, twice};

mod kept;

pub use self::kept::Kept;

/// What a change did besides what somebody asked for.
#[derive(Debug, Serialize)]
pub struct Done {
    /// To be sent back to `put_back`.
    pub undo: Vec<DayBefore>,
    pub moved: Vec<Moved>,
}

/// A day that changed, as it was before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayBefore {
    pub date: Date,
    pub who: Who,
    pub meal_id: Option<i64>,
    pub portions: Option<u32>,
    /// It was cooked on that day before.
    pub cooked_on: Option<Date>,
    /// The revision after the change: another one means that somebody changed it since.
    pub revision: i64,
}

/// A dinner that is on another day now, or nowhere.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Moved {
    pub meal_id: i64,
    pub name: String,
    /// It is the other evening of a dish that is cooked for two.
    pub again: bool,
    pub to: Option<Date>,
    /// Said when it is for others there than on the evening it left or than usual, or for a
    /// number of portions that somebody set. Not known to version 0.8.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub people: Option<People>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct People {
    pub who: Who,
    pub portions: Option<u32>,
}

/// Runs a change of the plan and notes what food is left by it. To be run atomically.
pub fn change<T>(
    store: &Store,
    today: Date,
    change: impl FnOnce(&Store) -> Result<T, AppError>,
) -> Result<(T, Done), AppError> {
    twice::note_cooked(store, today)?;
    // The dinners of the past had their food from where the page said then.
    shopping::note_eaten(store, today)?;
    let changed = part(store, today, change)?;
    leftover::note(store, today)?;
    Ok(changed)
}

/// A part of such a change, for one that has to know what that part did.
pub fn part<T>(
    store: &Store,
    today: Date,
    change: impl FnOnce(&Store) -> Result<T, AppError>,
) -> Result<(T, Done), AppError> {
    let before = store.plan()?;
    let result = change(store)?;
    twice::mend(store, today)?;
    let done = done(store, &before, today)?;
    Ok((result, done))
}

fn cooked_on(day: &PlanDay) -> Option<Date> {
    match day.twice {
        Twice::Again(cooked) => Some(cooked),
        Twice::No | Twice::Cooked { .. } => None,
    }
}

/// What makes two dinners the same one, wherever they are.
fn dish(day: &PlanDay) -> Option<(i64, bool)> {
    day.meal_id.map(|id| (id, cooked_on(day).is_some()))
}

fn done(store: &Store, before: &[PlanDay], today: Date) -> Result<Done, AppError> {
    let now = store.plan()?;
    let content = |day: &PlanDay| (day.who, day.meal_id, day.portions, cooked_on(day));
    let mut undo = Vec::new();
    let mut moved = Vec::new();
    for day in now.iter().filter(|day| day.date >= today) {
        let old = find(before, day.date);
        if old.map(content) == Some(content(day)) {
            continue;
        }
        undo.push(DayBefore {
            date: day.date,
            who: match old {
                Some(old) => old.who,
                None => eaters(store, before, day.date)?,
            },
            meal_id: old.and_then(|old| old.meal_id),
            portions: old.and_then(|old| old.portions),
            cooked_on: old.and_then(cooked_on),
            revision: day.revision,
        });
        let Some((old, (meal_id, again))) = old.and_then(|old| Some((old, dish(old)?))) else {
            continue;
        };
        if dish(day) == Some((meal_id, again)) {
            continue;
        }
        let is_it = |other: &&PlanDay| {
            let was = find(before, other.date).and_then(dish);
            other.date >= today && dish(other) == dish(old) && was != dish(old)
        };
        let there = now.iter().find(is_it);
        let people = match there {
            // Nobody said anything of that evening, and now it is for those of the dinner.
            Some(day) if day.who != eaters(store, before, day.date)? => Some(day),
            there => there.filter(|day| day.who != old.who || day.portions.is_some()),
        };
        moved.push(Moved {
            meal_id,
            name: store.meal(meal_id)?.data.name,
            again,
            to: there.map(|day| day.date),
            people: people.map(|day| People {
                who: day.who,
                portions: day.portions,
            }),
        });
    }
    Ok(Done { undo, moved })
}

/// More than any change touches: a week, and the evenings that eat some of it again.
const MOST_DAYS: usize = 14;

/// Puts the days back as they were, all of them or none: when somebody changed any since,
/// that holds. The food goes with the dinners. To be run in `change`.
pub fn put_back(store: &Store, days: &[DayBefore], today: Date) -> Result<(), AppError> {
    let is_again = |(index, day): (usize, &DayBefore)| {
        days.iter().take(index).any(|other| other.date == day.date)
    };
    if days.len() > MOST_DAYS || days.iter().enumerate().any(is_again) {
        return Err(AppError::invalid("Tohle najednou vrátit nejde."));
    }
    let mut plan = store.plan()?;
    for day in days {
        refuse_past(day.date, today)?;
        let is_gone = match day.meal_id {
            Some(id) => !store.offers_meal(id)?,
            None => false,
        };
        if day.revision != revision(find(&plan, day.date)) || is_gone {
            return Err(AppError::conflict(
                "Jídelníček mezitím změnil někdo jiný, proto se nic nevrátilo. Teď vidíte, co platí.",
            ));
        }
    }
    let is_eaten = |day: &DayBefore| day.who != Who::Nobody;
    let meal = |day: &DayBefore| day.meal_id.filter(|_| is_eaten(day));
    let wanted = |day: &DayBefore| meal(day).map(|id| (id, day.cooked_on.is_some()));
    for day in days {
        let Some(dinner) = wanted(day) else { continue };
        let is_there = |date: Date| find(&plan, date).and_then(dish) == Some(dinner);
        if is_there(day.date) {
            continue;
        }
        let is_to_leave =
            |other: &&DayBefore| is_there(other.date) && wanted(other) != Some(dinner);
        if let Some(other) = days.iter().find(is_to_leave) {
            change_places(store, day.date, other.date, today)?;
            plan = store.plan()?;
        }
    }
    for day in days {
        store.set_day(&PlanDay {
            date: day.date,
            who: day.who,
            meal_id: meal(day),
            revision: revision(find(&plan, day.date)),
            portions: day.portions.filter(|_| is_eaten(day)),
            twice: day.cooked_on.map_or(Twice::No, Twice::Again),
        })?;
    }
    Ok(())
}

/// Only the meals with their food; the rest is written afterwards.
fn change_places(store: &Store, one: Date, other: Date, today: Date) -> Result<(), AppError> {
    shopping::take_along(store, one, other, today)?;
    let plan = store.plan()?;
    let known = |date: Date| find(&plan, date).copied();
    let (Some(one), Some(other)) = (known(one), known(other)) else {
        return Ok(());
    };
    for (day, dinner) in [(one, other), (other, one)] {
        store.set_day(&PlanDay {
            meal_id: dinner.meal_id,
            twice: dinner.twice,
            ..day
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
