//! Meat and other food that spoils and that no planned dinner takes any more. The app
//! asks once what became of it.

use std::collections::HashSet;

use jiff::ToSpan;
use jiff::civil::Date;
use serde::Deserialize;

use crate::department::Department;
use crate::error::AppError;
use crate::food::basic_name;
use crate::shopping;
use crate::stock::{Left, Stock};
use crate::store::{LeftFood, Store};

/// Notes what is left after a change of the plan. To be run atomically with it.
pub fn note(store: &Store, today: Date) -> Result<(), AppError> {
    let Spoiling { meat, others } = spoiling(store, today)?;
    let left: Vec<Left> = meat.into_iter().chain(others).collect();
    for known in store.left_foods()? {
        // It has a dinner again. When that is called off too, it is asked again.
        if !left.iter().any(|food| food.key == known.key) {
            store.remove_left_food(&known.key)?;
        }
    }
    for food in left.iter().filter(|food| !food.use_up) {
        store.add_left_food(&food.key, &food.name, today)?;
    }
    Ok(())
}

/// What nobody answered about yet, one question after another: each meat and fish has
/// its own, the rest of a dinner one together. Asked the day it was left and the next
/// one.
pub fn to_ask(store: &Store, today: Date) -> Result<Vec<Vec<LeftFood>>, AppError> {
    let mut foods = store.left_foods()?;
    let since = today.saturating_sub(1.day());
    foods.retain(|food| !food.answered && food.day >= since);
    if foods.is_empty() {
        return Ok(Vec::new());
    }
    // Meanwhile it may have been eaten or marked in another way.
    let Spoiling { meat, others } = spoiling(store, today)?;
    let mut asked = |left: &Left| {
        let is_it = |food: &LeftFood| food.key == left.key && !left.use_up;
        foods.iter().position(is_it).map(|at| foods.swap_remove(at))
    };
    let mut questions: Vec<Vec<LeftFood>> = meat
        .iter()
        .map(|left| asked(left).into_iter().collect())
        .collect();
    questions.push(others.iter().filter_map(asked).collect());
    questions.retain(|foods| !foods.is_empty());
    Ok(questions)
}

/// What a household does with food that was left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Answer {
    /// It is to be used up in the next days.
    Soon,
    /// It waits in the freezer for any dinner.
    Frozen,
    /// Nothing is left of it, so the list asks for it again.
    Gone,
}

/// Answers about a food that was asked about, whether anybody put it away or planned a
/// dinner from it since then or not. The last word holds, whichever phone it comes from.
/// `stamp` is the number of the last change when the question was asked: nobody said
/// anything about what was bought later. To be run atomically.
pub fn answer(
    store: &Store,
    key: &str,
    answer: Answer,
    stamp: i64,
    today: Date,
) -> Result<(), AppError> {
    shopping::bring_home(store, &HashSet::from([key.to_owned()]), today)?;
    let mut pantry = store.pantry()?.into_iter();
    // What is always there was not left of anything.
    let bought = pantry.find(|item| item.food.key() == key && item.bought_for.is_some());
    if let Some(item) = bought {
        if store.is_bought_after(key, stamp)? {
            // Nobody can tell the two apart.
            return Err(AppError::invalid(format!(
                "„{}“ jste mezitím koupili znovu, takže odpověď neplatí. Co z\u{a0}toho \
                 nemáte, odeberte v\u{a0}Doma nebo v\u{a0}košíku.",
                basic_name(&item.name)
            )));
        }
        match answer {
            Answer::Soon => store.mark_in_pantry(item.id, true, false)?,
            Answer::Frozen => store.mark_in_pantry(item.id, false, true)?,
            Answer::Gone => store.remove_from_pantry(item.id, item.revision)?,
        }
    }
    // Whatever was taken out for a dinner that was called off, this is later.
    store.forget_all_taken_out(key)?;
    store.answer_left_food(key)
}

/// What is left of the food that spoils.
struct Spoiling {
    /// Fish as well.
    meat: Vec<Left>,
    others: Vec<Left>,
}

fn spoiling(store: &Store, today: Date) -> Result<Spoiling, AppError> {
    let left = Stock::of(store)?.left_over(today);
    let placements = store.placements()?;
    let is_meat = |food: &Left| Department::is_meat(&placements, &food.key, &food.name);
    let (meat, mut others): (Vec<Left>, Vec<Left>) = left.into_iter().partition(is_meat);
    others.retain(|food| {
        let department = Department::placed(&placements, &food.key, &food.name);
        department.spoils(&food.name)
    });
    Ok(Spoiling { meat, others })
}

#[cfg(test)]
mod tests;
