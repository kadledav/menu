//! What the quick dinner of one evening stands in for. Only the last one is kept: the next
//! day nobody asks any more.

use jiff::civil::Date;
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::{Store, read_json, written_json};
use crate::error::AppError;

impl Store {
    pub fn stand_in<T: DeserializeOwned>(&self, date: Date) -> Result<Option<T>, AppError> {
        Ok(self
            .db
            .prepare_cached("SELECT planned FROM stand_in WHERE date = ?1")?
            .query_row([date.to_string()], |row| read_json(row, 0))
            .optional()?)
    }

    pub fn set_stand_in(&self, date: Date, planned: &impl Serialize) -> Result<(), AppError> {
        self.db.execute(
            "INSERT OR REPLACE INTO stand_in (id, date, planned) VALUES (1, ?1, ?2)",
            params![date.to_string(), written_json(planned)?],
        )?;
        Ok(())
    }

    pub fn forget_stand_in(&self) -> Result<(), AppError> {
        self.db.execute("DELETE FROM stand_in", [])?;
        Ok(())
    }
}
