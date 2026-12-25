//! The dinners that both phones offer tonight. Only the last ones are kept, with a number
//! that grows with every other ones, also when nothing is offered any more.

use jiff::civil::Date;
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::{Store, read_date, read_json, written_json};
use crate::error::AppError;

/// Dinners offered on a day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Numbered<T> {
    pub number: i64,
    pub date: Date,
    pub offered: T,
}

impl Store {
    pub fn shared_three<T: DeserializeOwned>(&self) -> Result<Option<Numbered<T>>, AppError> {
        Ok(self
            .db
            .prepare_cached("SELECT number, date, offered FROM shared_three")?
            .query_row([], |row| {
                Ok(Numbered {
                    number: row.get(0)?,
                    date: read_date(row, 1)?,
                    offered: read_json(row, 2)?,
                })
            })
            .optional()?)
    }

    pub fn set_shared_three<T: Serialize>(&self, three: &Numbered<T>) -> Result<(), AppError> {
        self.db.execute(
            "INSERT OR REPLACE INTO shared_three (id, number, date, offered)
             VALUES (1, ?1, ?2, ?3)",
            params![
                three.number,
                three.date.to_string(),
                written_json(&three.offered)?
            ],
        )?;
        Ok(())
    }
}
