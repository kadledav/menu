//! How often the household wants a meal: asked the day after it was for dinner,
//! or said on the recipe. Until somebody says it, a meal is offered as any other.

use jiff::ToSpan;
use jiff::civil::Date;

use crate::error::AppError;
use crate::planner::find;
use crate::store::{Meal, PlanDay, Store, Taste};

/// The dinner of yesterday, when nobody said yet how they like it. Nobody has to
/// answer: tomorrow it is not asked about any more.
pub fn to_ask(store: &Store, plan: &[PlanDay], today: Date) -> Result<Option<Meal>, AppError> {
    let yesterday = today.saturating_sub(1.day());
    let Some(id) = find(plan, yesterday).and_then(|day| day.meal_id) else {
        return Ok(None);
    };
    if !store.offers_meal(id)? {
        return Ok(None);
    }
    Ok(Some(store.meal(id)?).filter(|meal| meal.taste.is_none()))
}

/// Answers what was said before, for taking it back. To be run atomically.
pub fn say(store: &Store, meal_id: i64, taste: Option<Taste>) -> Result<Option<Taste>, AppError> {
    if !store.offers_meal(meal_id)? {
        return Err(AppError::NotFound);
    }
    let before = store.meal(meal_id)?.taste;
    store.set_taste(meal_id, taste)?;
    Ok(before)
}
