//! How long the app remembers that somebody did not feel like a meal.

use std::collections::HashMap;

use jiff::ToSpan;
use jiff::civil::Date;
use serde::Deserialize;

use crate::dates::days_between;
use crate::error::AppError;
use crate::store::{Refusal, Store};

/// After this many days a refusal is forgotten.
const FORGOTTEN_AFTER_DAYS: i32 = 48;

/// Where a meal was refused.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum During {
    /// While planning a week: nobody feels like it these days.
    Planning,
    /// Tonight something else was wanted. That says less about the meal: there
    /// may be no time for it, or it is too hot for a soup.
    Tonight,
}

impl During {
    fn strength(self) -> f64 {
        match self {
            Self::Planning => 1.0,
            Self::Tonight => 0.5,
        }
    }
}

/// What is left of a refusal after so many days: (1 − days / 48)². That is a
/// half after two weeks, 2 % after six and nothing after seven.
fn left_after(days: i32) -> f64 {
    let left = 1.0 - f64::from(days.max(0)) / f64::from(FORGOTTEN_AFTER_DAYS);
    left.max(0.0).powi(2)
}

/// How much each refused meal is refused on that day, from 0 to 1.
pub fn in_force(store: &Store, today: Date) -> Result<HashMap<i64, f64>, AppError> {
    let mut refused: HashMap<i64, f64> = HashMap::new();
    for refusal in store.refusals()? {
        let left = refusal.strength * left_after(days_between(refusal.date, today));
        let all = refused.entry(refusal.meal_id).or_default();
        *all = (*all + left).min(1.0);
    }
    Ok(refused)
}

/// Remembers a refusal and drops those that do not count any more. Said again
/// the same day it changes nothing. To be run atomically.
pub fn refuse(store: &Store, meal_id: i64, during: During, today: Date) -> Result<(), AppError> {
    store.forget_refusals_before(today.saturating_sub(FORGOTTEN_AFTER_DAYS.days()))?;
    store.add_refusal(&Refusal {
        meal_id,
        date: today,
        strength: during.strength(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::MealData;

    fn date(offset: i32) -> Date {
        "2026-12-21".parse::<Date>().expect("a date") + offset.days()
    }

    #[test]
    fn a_refusal_fades_away() {
        assert_eq!(left_after(0), 1.0);
        assert!((left_after(14) - 0.5).abs() < 0.01);
        assert!(left_after(42) < 0.02);
        assert_eq!(left_after(48), 0.0);
        assert_eq!(left_after(1000), 0.0);
        // A clock that was set back.
        assert_eq!(left_after(-3), 1.0);
    }

    #[test]
    fn refusals_add_up_and_the_old_ones_are_dropped() {
        let store = Store::in_memory().expect("in-memory database");
        let meal = MealData {
            name: "Rizoto".to_owned(),
            servings: 4,
            minutes: None,
            kids_eat: true,
            ingredients: String::new(),
            steps: String::new(),
        };
        let id = store.add_meal(&meal).expect("added");
        let refused = |day| {
            in_force(&store, date(day))
                .expect("refusals")
                .get(&id)
                .copied()
                .unwrap_or_default()
        };
        refuse(&store, id, During::Tonight, date(0)).expect("refused");
        assert_eq!(refused(0), 0.5);
        refuse(&store, id, During::Planning, date(0)).expect("refused");
        refuse(&store, id, During::Tonight, date(0)).expect("refused");
        assert_eq!(refused(0), 1.0);
        refuse(&store, id, During::Planning, date(14)).expect("refused");
        assert_eq!(refused(14), 1.0);
        assert!(refused(28) > left_after(14));

        refuse(&store, 999, During::Planning, date(60)).expect("nothing to refuse");
        assert_eq!(store.refusals().expect("refusals").len(), 1);
        refuse(&store, 999, During::Planning, date(70)).expect("nothing to refuse");
        assert!(store.refusals().expect("refusals").is_empty());
    }
}
