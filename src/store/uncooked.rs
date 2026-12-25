//! Dinners that were planned and not cooked, and the way back from it.

use jiff::civil::Date;
use rusqlite::{OptionalExtension, params};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::{
    FoodState, PlanDay, Store, Twice, Who, read_date, read_json, read_optional_date, written_json,
};
use crate::error::AppError;

/// A dinner of the past that nobody cooked, or nobody ate when it was cooked before. `W`
/// tells how what made way for it comes back.
#[derive(Debug, Clone)]
pub struct Uncooked<W> {
    pub date: Date,
    pub meal_id: i64,
    /// How the evening was planned.
    pub who: Who,
    pub portions: Option<u32>,
    /// The day before, on which it was cooked for this evening as well.
    pub cooked_on: Option<Date>,
    pub later: Option<Later<W>>,
    pub fell: Option<Fell>,
    /// None when something else changed the food in between.
    pub food: Option<FoodBefore>,
}

/// The way back for the food.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FoodBefore {
    pub state: FoodState,
    /// The digest of what was known once the dinner was off. While that is so, nothing
    /// else has changed the food.
    pub after: String,
}

/// The evening that got the dinner instead.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Later<W> {
    pub date: Date,
    /// Of the day with the dinner.
    pub revision: i64,
    /// Who was to eat then before that, and how much, when anybody said so.
    pub people: Option<(Who, Option<u32>)>,
    /// Another dinner was planned for then and made way. Not known to version 0.8.
    #[serde(default = "Option::default")]
    pub made_way: Option<W>,
}

/// The second evening of a dish that was not cooked on the first one, as it was planned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fell {
    pub date: Date,
    pub who: Who,
    pub portions: Option<u32>,
    /// Of the day without the dinner.
    pub revision: i64,
}

impl<W> Uncooked<W> {
    /// The day as it was planned.
    pub fn planned(&self, revision: i64) -> PlanDay {
        PlanDay {
            date: self.date,
            who: self.who,
            meal_id: Some(self.meal_id),
            revision,
            portions: self.portions,
            twice: self.cooked_on.map_or(Twice::No, Twice::Again),
        }
    }

    /// The second evening as it was planned, if there was any.
    pub fn planned_again(&self, revision: i64) -> Option<PlanDay> {
        let fell = self.fell?;
        Some(PlanDay {
            date: fell.date,
            who: fell.who,
            meal_id: Some(self.meal_id),
            revision,
            portions: fell.portions,
            twice: Twice::Again(self.date),
        })
    }
}

impl Store {
    pub fn uncooked<W: DeserializeOwned>(
        &self,
        date: Date,
    ) -> Result<Option<Uncooked<W>>, AppError> {
        Ok(self
            .db
            .prepare_cached(
                "SELECT date, meal_id, who, portions, later, food, fell, cooked_on
                 FROM uncooked WHERE date = ?1",
            )?
            .query_row([date.to_string()], |row| {
                let who: String = row.get(2)?;
                let is_there = |at: usize| -> rusqlite::Result<bool> {
                    Ok(row.get::<_, Option<String>>(at)?.is_some())
                };
                Ok(Uncooked {
                    date: read_date(row, 0)?,
                    meal_id: row.get(1)?,
                    who: Who::from_column(&who),
                    portions: row.get(3)?,
                    later: is_there(4)?.then(|| read_json(row, 4)).transpose()?,
                    food: is_there(5)?.then(|| read_json(row, 5)).transpose()?,
                    fell: is_there(6)?.then(|| read_json(row, 6)).transpose()?,
                    cooked_on: read_optional_date(row, 7)?,
                })
            })
            .optional()?)
    }

    pub fn set_uncooked<W: Serialize>(&self, dinner: &Uncooked<W>) -> Result<(), AppError> {
        self.db.execute(
            "INSERT OR REPLACE INTO uncooked
             (date, meal_id, who, portions, later, food, fell, cooked_on)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                dinner.date.to_string(),
                dinner.meal_id,
                dinner.who.as_str(),
                dinner.portions,
                dinner.later.as_ref().map(written_json).transpose()?,
                dinner.food.as_ref().map(written_json).transpose()?,
                dinner.fell.as_ref().map(written_json).transpose()?,
                dinner.cooked_on.map(|date| date.to_string()),
            ],
        )?;
        Ok(())
    }

    pub fn forget_uncooked_before(&self, day: Date) -> Result<(), AppError> {
        self.db
            .execute("DELETE FROM uncooked WHERE date < ?1", [day.to_string()])?;
        Ok(())
    }

    /// It was cooked.
    pub fn remove_uncooked(&self, date: Date) -> Result<(), AppError> {
        self.db
            .execute("DELETE FROM uncooked WHERE date = ?1", [date.to_string()])?;
        Ok(())
    }
}
