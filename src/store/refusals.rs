//! Meals somebody did not feel like.

use jiff::civil::Date;
use rusqlite::params;

use super::{Store, read_date};
use crate::error::AppError;

#[derive(Debug, Clone, Copy)]
pub struct Refusal {
    pub meal_id: i64,
    pub date: Date,
    /// From 0 to 1.
    pub strength: f64,
}

impl Store {
    pub fn refusals(&self) -> Result<Vec<Refusal>, AppError> {
        Ok(self
            .db
            .prepare_cached("SELECT meal_id, date, strength FROM refusal")?
            .query_map([], |row| {
                Ok(Refusal {
                    meal_id: row.get(0)?,
                    date: read_date(row, 1)?,
                    strength: row.get(2)?,
                })
            })?
            .collect::<Result<_, _>>()?)
    }

    /// A meal has one refusal a day, the strongest of them. One that is not
    /// there any more has none.
    pub fn add_refusal(&self, refusal: &Refusal) -> Result<(), AppError> {
        self.db.execute(
            "INSERT INTO refusal (meal_id, date, strength)
             SELECT id, ?2, ?3 FROM meal WHERE id = ?1 AND archived = 0
             ON CONFLICT DO UPDATE SET strength = max(strength, excluded.strength)",
            params![refusal.meal_id, refusal.date.to_string(), refusal.strength],
        )?;
        Ok(())
    }

    pub fn remove_refusal(&self, meal_id: i64, date: Date) -> Result<(), AppError> {
        self.db.execute(
            "DELETE FROM refusal WHERE meal_id = ?1 AND date = ?2",
            params![meal_id, date.to_string()],
        )?;
        Ok(())
    }

    pub fn forget_refusals_of(&self, meal_id: i64) -> Result<(), AppError> {
        self.db
            .execute("DELETE FROM refusal WHERE meal_id = ?1", [meal_id])?;
        Ok(())
    }

    pub fn forget_refusals_before(&self, date: Date) -> Result<(), AppError> {
        self.db
            .execute("DELETE FROM refusal WHERE date < ?1", [date.to_string()])?;
        Ok(())
    }
}
