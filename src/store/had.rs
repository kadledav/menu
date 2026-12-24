//! What phones said they have at home this time, for the dinners of one list.

use jiff::civil::Date;
use rusqlite::params;
use serde::{Deserialize, Serialize};

use super::{Store, read_date, read_json, written_json};
use crate::amounts::Amounts;
use crate::error::AppError;

/// Somebody has a food for these dinners, however much of it they need.
#[derive(Debug, Clone, PartialEq)]
pub struct Had {
    /// The change that said so.
    pub mark: String,
    /// Monday of the list.
    pub week: Date,
    pub key: String,
    pub dinners: Vec<HadDinner>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HadDinner {
    pub date: Date,
    /// Another meal planned for that day has to be bought for.
    pub meal_id: i64,
    /// This much of it was at home or bought already. What they have is the rest.
    pub on_top_of: Amounts,
    /// It was cooked for two evenings when somebody said it. Otherwise what another evening
    /// needs since has to be bought.
    #[serde(default)]
    pub twice: bool,
}

impl Store {
    /// Of all weeks, in the order they came.
    pub fn had(&self) -> Result<Vec<Had>, AppError> {
        Ok(self
            .db
            .prepare_cached("SELECT mark, week, item_key, dinners FROM had ORDER BY rowid")?
            .query_map([], |row| {
                Ok(Had {
                    mark: row.get(0)?,
                    week: read_date(row, 1)?,
                    key: row.get(2)?,
                    dinners: read_json(row, 3)?,
                })
            })?
            .collect::<Result<_, _>>()?)
    }

    pub fn add_had(&self, had: &Had) -> Result<(), AppError> {
        self.db.execute(
            "INSERT OR REPLACE INTO had (mark, week, item_key, dinners) VALUES (?1, ?2, ?3, ?4)",
            params![
                had.mark,
                had.week.to_string(),
                had.key,
                written_json(&had.dinners)?
            ],
        )?;
        Ok(())
    }

    pub fn remove_had(&self, had: &Had) -> Result<(), AppError> {
        self.db.execute(
            "DELETE FROM had WHERE mark = ?1 AND week = ?2 AND item_key = ?3",
            params![had.mark, had.week.to_string(), had.key],
        )?;
        Ok(())
    }
}
