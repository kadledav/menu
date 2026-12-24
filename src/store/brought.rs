//! What of the baskets is at home already, for phones that tell late that they
//! bought the very same.

use std::collections::BTreeSet;

use jiff::civil::Date;
use rusqlite::params;

use super::{Store, read_amounts, read_date, read_json, written, written_json};
use crate::amounts::Amounts;
use crate::error::AppError;

/// A tick that was put away, or of which nothing was left when it was told.
#[derive(Debug, Clone, PartialEq)]
pub struct Brought {
    /// Monday of its list.
    pub week: Date,
    pub key: String,
    /// As much as was put away.
    pub amounts: Amounts,
    /// The days of the dinners it was ticked for.
    pub days: BTreeSet<Date>,
    /// The changes it was made of.
    pub marks: BTreeSet<String>,
    /// The day it was put away.
    pub day: Date,
    /// The number of the last change by then: a list from before has a lower one.
    pub number: i64,
}

impl Store {
    pub fn brought(&self, week: Date, key: &str) -> Result<Vec<Brought>, AppError> {
        Ok(self
            .db
            .prepare_cached(
                "SELECT week, item_key, amounts, days, marks, day, number FROM brought
                 WHERE week = ?1 AND item_key = ?2",
            )?
            .query_map([&week.to_string(), key], |row| {
                Ok(Brought {
                    week: read_date(row, 0)?,
                    key: row.get(1)?,
                    amounts: read_amounts(row, 2)?,
                    days: read_json(row, 3)?,
                    marks: read_json(row, 4)?,
                    day: read_date(row, 5)?,
                    number: row.get(6)?,
                })
            })?
            .collect::<Result<_, _>>()?)
    }

    /// Did anybody say after the change with this number that they bought this food? It
    /// may be at home by now.
    pub fn is_bought_after(&self, key: &str, number: i64) -> Result<bool, AppError> {
        let sql = "SELECT EXISTS (SELECT 1 FROM sent_change WHERE number > ?2 AND id IN (
                       SELECT mark FROM purchase WHERE item_key = ?1
                       UNION ALL
                       SELECT value FROM brought, json_each(brought.marks) WHERE item_key = ?1))";
        Ok(self
            .db
            .prepare_cached(sql)?
            .query_row(params![key, number], |row| row.get(0))?)
    }

    /// Was any of this food put away after the change with this number? Not when nothing of
    /// it was left by then.
    pub fn is_put_away_after(&self, key: &str, number: i64) -> Result<bool, AppError> {
        let sql = "SELECT EXISTS (SELECT 1 FROM brought
                       WHERE item_key = ?1 AND number > ?2 AND days <> '[]'
                       AND (amounts = '{}'
                            OR EXISTS (SELECT 1 FROM json_each(amounts) WHERE value > 0)))";
        Ok(self
            .db
            .prepare_cached(sql)?
            .query_row(params![key, number], |row| row.get(0))?)
    }

    pub fn note_brought(&self, brought: &Brought) -> Result<(), AppError> {
        self.db.execute(
            "INSERT INTO brought (week, item_key, amounts, days, marks, day, number)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                brought.week.to_string(),
                brought.key,
                written(&brought.amounts)?,
                written_json(&brought.days)?,
                written_json(&brought.marks)?,
                brought.day.to_string(),
                brought.number,
            ],
        )?;
        Ok(())
    }
}
