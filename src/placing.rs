//! A meal picked from the recipes gets a day.

use jiff::civil::Date;
use serde::Deserialize;

use crate::error::AppError;
use crate::moving::{Move, Shown, move_apart};
use crate::planner::{DayChange, change_day, eaters, find, portions_kept};
use crate::store::{PlanDay, Store, Who};

#[derive(Debug, Deserialize)]
pub struct Place {
    pub meal_id: i64,
    pub on: Shown,
    /// A day without a dinner, where the one that is there now goes. Without it
    /// that one is dropped.
    #[serde(default)]
    pub other_to: Option<Shown>,
    /// Who eats, when somebody said so; otherwise whoever does then.
    #[serde(default)]
    pub who: Option<Who>,
}

/// Plans a meal for the day, for whoever eats then and for as many portions as somebody
/// set for that evening. To be run atomically.
pub fn place_meal(store: &Store, wish: &Place, today: Date) -> Result<(), AppError> {
    let mut on = wish.on;
    let plan = store.plan()?;
    let who = match wish.who {
        Some(who) if who != Who::Nobody => who,
        _ => eaters(store, &plan, on.date)?,
    };
    let portions = portions_kept(find(&plan, on.date), who);
    if let Some(to) = wish.other_to {
        // The two would only change places, and the other one would get lost.
        let is_taken = |day: &PlanDay| day.date == to.date && day.meal_id.is_some();
        if plan.iter().any(is_taken) {
            return Err(AppError::conflict(
                "Jídelníček mezitím změnil někdo jiný, proto se nic nenaplánovalo. Zkuste to znovu.",
            ));
        }
        let other = Move {
            from: on,
            to,
            nobody_cooks: false,
        };
        move_apart(store, &other, &[on.date], today)?;
        on.revision += 1;
    }
    let change = DayChange {
        who,
        meal_id: Some(wish.meal_id),
        revision: on.revision,
        portions,
    };
    change_day(store, on.date, &change, today).map(|_| ())
}
