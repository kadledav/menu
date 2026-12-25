//! Three dinners to choose from at once. One tap decides, or none of them will do.

use jiff::civil::Date;

use crate::error::AppError;
use crate::offers::{AT_ONCE, Offers, Suggestion, is_too_long};
use crate::picker::Wish;
use crate::planner::SuggestRequest;
use crate::refusal::{self, During, refuse};
use crate::store::{Store, Who};

mod shared;

pub use self::shared::{
    Mark, Open, Opened, SharedThree, close, mark, mark_sent, open, refuse_gone, shared,
};

/// Dinners for one day that differ from one another. Fewer when there are not so many.
pub fn offers(
    store: &Store,
    request: &SuggestRequest,
    today: Date,
    random: impl FnMut() -> f64,
) -> Result<Vec<Suggestion>, AppError> {
    let SuggestRequest {
        date,
        who,
        new_dishes,
        ..
    } = *request;
    let offers = Offers::new(store, store.plan()?, today, new_dishes)?;
    offers
        .pick_several(date, &request.wish(), new_dishes, random)
        .into_iter()
        .map(|id| offers.suggestion(id, date, who))
        .collect()
}

/// The dinners for today that a phone had on the screen before, as they are now. Without
/// those that are not on the list any more.
pub fn shown(
    store: &Store,
    meals: &[i64],
    who: Who,
    today: Date,
) -> Result<Vec<Suggestion>, AppError> {
    let offers = Offers::new(store, store.plan()?, today, true)?;
    let wish = Wish {
        for_kids: who == Who::Family,
        ..Wish::default()
    };
    offers
        .still_fit(checked(meals)?, today, &wish)
        .into_iter()
        .map(|id| offers.suggestion(id, today, who))
        .collect()
}

/// Remembers that nobody wanted any of these. Said again it changes nothing. To be run
/// atomically.
pub fn none_of(store: &Store, meals: &[i64], today: Date) -> Result<(), AppError> {
    for id in checked(meals)? {
        if store.offers_meal(*id)? {
            let is_long = is_too_long(&store.meal(*id)?, today);
            refuse(store, *id, During::Three, is_long, today)?;
        }
    }
    Ok(())
}

/// Takes that back, said on `date`. To be run atomically.
pub fn again(store: &Store, meals: &[i64], date: Date) -> Result<(), AppError> {
    checked(meals)?
        .iter()
        .try_for_each(|id| refusal::take_back(store, *id, During::Three, date))
}

fn checked(meals: &[i64]) -> Result<&[i64], AppError> {
    match meals.len() <= AT_ONCE {
        true => Ok(meals),
        false => Err(AppError::invalid("Najednou se nabízejí nejvýš tři jídla.")),
    }
}

#[cfg(test)]
mod tests;
