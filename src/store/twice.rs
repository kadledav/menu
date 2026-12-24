//! A dish cooked once and eaten on two evenings: the plan has both of them, and the
//! second one says on what day it is cooked.

use jiff::civil::Date;
use rusqlite::params;

use super::{PlanDay, Store, Who};
use crate::error::AppError;

/// Is the dinner of a day cooked for two evenings?
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Twice {
    #[default]
    No,
    /// It is, on that day. Follows from the other evening, so it is read with the plan and
    /// never written.
    Cooked {
        /// The other evening. None when it has something else meanwhile, though the dish
        /// was cooked for both.
        again: Option<Date>,
        amount: Amount,
    },
    /// It was cooked on this day before; nobody cooks.
    Again(Date),
}

/// For how many a dish is cooked that is for two evenings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Amount {
    /// For those who eat on the day it is cooked, and for these on the other one.
    With(Who, Option<u32>),
    /// It is cooked already: for so many portions together, whoever eats them.
    Portions(f64),
}

/// Tells the days that a dish is cooked on for whom it is besides. `cooked_for` has the
/// portions written down once it was cooked.
pub(super) fn link(plan: &mut [PlanDay], cooked_for: &[(Date, f64)]) {
    let seconds: Vec<PlanDay> = plan
        .iter()
        .filter(|day| matches!(day.twice, Twice::Again(_)))
        .copied()
        .collect();
    for day in plan.iter_mut().filter(|day| day.twice == Twice::No) {
        let is_it = |second: &&PlanDay| {
            second.twice == Twice::Again(day.date) && second.meal_id == day.meal_id
        };
        let second = seconds.iter().find(is_it);
        let known = cooked_for.iter().find(|(date, _)| *date == day.date);
        let amount = known
            .map(|(_, portions)| Amount::Portions(*portions))
            .or_else(|| second.map(|second| Amount::With(second.who, second.portions)));
        if let Some(amount) = amount {
            day.twice = Twice::Cooked {
                again: second.map(|second| second.date),
                amount,
            };
        }
    }
}

impl Store {
    /// Writes down for how many portions a dish was cooked. That holds from now on,
    /// whatever becomes of the other evening.
    pub fn note_cooked_for(&self, date: Date, portions: f64) -> Result<(), AppError> {
        self.db.execute(
            "UPDATE plan SET cooked_for = ?2 WHERE date = ?1",
            params![date.to_string(), portions],
        )?;
        Ok(())
    }
}
