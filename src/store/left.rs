//! Food left after dinners that were called off, and whether somebody was asked
//! about it.

use jiff::civil::Date;
use rusqlite::params;

use super::{Store, read_date};
use crate::error::AppError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftFood {
    pub key: String,
    pub name: String,
    /// The day it was left.
    pub day: Date,
    pub answered: bool,
}

impl Store {
    pub fn left_foods(&self) -> Result<Vec<LeftFood>, AppError> {
        Ok(self
            .db
            .prepare_cached("SELECT item_key, name, day, answered FROM left_food ORDER BY rowid")?
            .query_map([], |row| {
                Ok(LeftFood {
                    key: row.get(0)?,
                    name: row.get(1)?,
                    day: read_date(row, 2)?,
                    answered: row.get(3)?,
                })
            })?
            .collect::<Result<_, _>>()?)
    }

    /// One that is known stays as it is.
    pub fn add_left_food(&self, key: &str, name: &str, day: Date) -> Result<(), AppError> {
        self.db.execute(
            "INSERT INTO left_food (item_key, name, day) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING",
            params![key, name, day.to_string()],
        )?;
        Ok(())
    }

    pub fn answer_left_food(&self, key: &str) -> Result<(), AppError> {
        self.db.execute(
            "UPDATE left_food SET answered = 1 WHERE item_key = ?1",
            [key],
        )?;
        Ok(())
    }

    pub fn remove_left_food(&self, key: &str) -> Result<(), AppError> {
        self.db
            .execute("DELETE FROM left_food WHERE item_key = ?1", [key])?;
        Ok(())
    }
}
