//! What somebody took out of the freezer for a dinner of the next day.

use jiff::civil::Date;
use rusqlite::params;

use super::{Store, read_date};
use crate::error::AppError;

/// Food that is out of the freezer for this dinner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakenOut {
    pub date: Date,
    pub key: String,
    pub meal_id: i64,
}

impl Store {
    pub fn taken_out(&self) -> Result<Vec<TakenOut>, AppError> {
        Ok(self
            .db
            .prepare_cached("SELECT date, item_key, meal_id FROM taken_out ORDER BY date")?
            .query_map([], |row| {
                Ok(TakenOut {
                    date: read_date(row, 0)?,
                    key: row.get(1)?,
                    meal_id: row.get(2)?,
                })
            })?
            .collect::<Result<_, _>>()?)
    }

    pub fn take_out(&self, food: &TakenOut) -> Result<(), AppError> {
        self.db.execute(
            "INSERT OR IGNORE INTO taken_out (date, item_key, meal_id) VALUES (?1, ?2, ?3)",
            params![food.date.to_string(), food.key, food.meal_id],
        )?;
        Ok(())
    }

    /// It was not taken out, or that does not matter any more.
    pub fn forget_taken_out(&self, food: &TakenOut) -> Result<(), AppError> {
        self.db.execute(
            "DELETE FROM taken_out WHERE date = ?1 AND item_key = ?2 AND meal_id = ?3",
            params![food.date.to_string(), food.key, food.meal_id],
        )?;
        Ok(())
    }

    /// Somebody said what became of the food since.
    pub fn forget_all_taken_out(&self, key: &str) -> Result<(), AppError> {
        self.db
            .execute("DELETE FROM taken_out WHERE item_key = ?1", [key])?;
        Ok(())
    }
}
