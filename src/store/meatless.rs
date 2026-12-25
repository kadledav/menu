//! Evenings without meat, and the meals of which a person said whether they have some.

use std::collections::HashSet;

use jiff::civil::Date;
use rusqlite::params;

use super::{Store, meal_changed, read_date};
use crate::error::AppError;

impl Store {
    /// Is dinner to be without meat that day, whichever it is?
    pub fn is_meatless_evening(&self, date: Date) -> Result<bool, AppError> {
        Ok(self
            .db
            .prepare_cached("SELECT 1 FROM meatless_evening WHERE date = ?1")?
            .exists([date.to_string()])?)
    }

    /// Those from that day on.
    pub fn meatless_evenings(&self, from: Date) -> Result<HashSet<Date>, AppError> {
        self.db
            .prepare_cached("SELECT date FROM meatless_evening WHERE date >= ?1")?
            .query_map([from.to_string()], |row| read_date(row, 0))?
            .map(|date| Ok(date?))
            .collect()
    }

    pub fn set_meatless_evening(&self, date: Date, is_meatless: bool) -> Result<(), AppError> {
        let change = match is_meatless {
            true => "INSERT OR IGNORE INTO meatless_evening (date) VALUES (?1)",
            false => "DELETE FROM meatless_evening WHERE date = ?1",
        };
        self.db.execute(change, [date.to_string()])?;
        Ok(())
    }

    /// Notes whether a meal is without meat, as somebody said, or that its ingredients say
    /// it. Goes with a change of the meal, which looks after its revision.
    pub fn set_meatless(&self, id: i64, is_meatless: Option<bool>) -> Result<(), AppError> {
        let changed = self.db.execute(
            "UPDATE meal SET meatless = ?2 WHERE id = ?1",
            params![id, is_meatless],
        )?;
        meal_changed(changed)
    }
}
