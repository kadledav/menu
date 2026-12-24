//! Meat and fish for the dinner of tomorrow that is still in the freezer: the first screen
//! says so until somebody takes it out.

use jiff::ToSpan;
use jiff::civil::Date;
use serde::Serialize;

use crate::error::AppError;
use crate::stock::{Frozen, Stock, is_time_to_thaw};
use crate::store::{PlanDay, Store, TakenOut};

/// To be sent back when it is out, see `say`.
#[derive(Debug, Serialize)]
pub struct Freezer {
    pub date: Date,
    pub meal_id: i64,
    pub foods: Vec<Frozen>,
}

/// What is to be taken out today, when anything is.
pub fn to_take_out(
    store: &Store,
    plan: &[PlanDay],
    today: Date,
) -> Result<Option<Freezer>, AppError> {
    let date = today.saturating_add(1.day());
    let dinner = plan.iter().find(|day| day.date == date);
    let Some(meal_id) = dinner.and_then(|day| day.meal_id) else {
        return Ok(None);
    };
    let mut foods = Stock::planned(store, plan)?.to_thaw(date);
    if foods.is_empty() {
        return Ok(None);
    }
    let out = store.taken_out()?;
    let is_out = |food: &Frozen| {
        let is_it =
            |out: &TakenOut| (out.date, out.meal_id) == (date, meal_id) && out.key == food.key;
        out.iter().any(is_it)
    };
    foods.retain(|food| !is_out(food));
    Ok((!foods.is_empty()).then_some(Freezer {
        date,
        meal_id,
        foods,
    }))
}

/// Somebody took the foods with these keys out for that dinner, or takes that back. The
/// last word holds, whichever phone it comes from, and also when the dinner was changed
/// meanwhile: the food is out all the same.
pub fn say(
    store: &Store,
    (date, meal_id): (Date, i64),
    keys: Vec<String>,
    is_out: bool,
    today: Date,
) -> Result<(), AppError> {
    if !is_time_to_thaw(date, today) {
        return Err(AppError::invalid(
            "Z mrazáku se vyndává jen na zítřek, proto se nic nezměnilo.",
        ));
    }
    // Checked, as nothing else tells the phone of a dish that never was.
    store.meal(meal_id)?;
    for key in keys {
        let food = TakenOut { date, key, meal_id };
        match is_out {
            true => store.take_out(&food)?,
            false => store.forget_taken_out(&food)?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
