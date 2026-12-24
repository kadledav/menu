//! How often the household wants a meal: asked the day after it was for dinner,
//! or said on the recipe. Until somebody says it, a meal is offered as any other.

use jiff::ToSpan;
use jiff::civil::Date;

use crate::error::AppError;
use crate::store::{PlanDay, Store, Taste};
use crate::uncooked::{self, Evening};

/// The dinner of yesterday, when nobody said yet how they like it nor that it was not
/// cooked. Nobody has to answer: tomorrow it is not asked about any more.
pub fn to_ask(store: &Store, plan: &[PlanDay], today: Date) -> Result<Option<Evening>, AppError> {
    let yesterday = today.saturating_sub(1.day());
    let Some(evening) = uncooked::evening(store, plan, yesterday, today)? else {
        return Ok(None);
    };
    // Of a dish that is eaten once more somebody hears after that.
    let is_asked = !evening.is_uncooked
        && evening.again.is_none()
        && store.offers_meal(evening.meal_id)?
        && store.meal(evening.meal_id)?.taste.is_none();
    Ok(is_asked.then_some(evening))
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
