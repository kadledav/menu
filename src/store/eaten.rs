//! What the dinners of the last days took of the food, for one that was not cooked after
//! all.

use jiff::civil::Date;
use rusqlite::{Row, params};
use serde::{Deserialize, Serialize};

use super::{Kept, Store, read_date, read_json, written_json};
use crate::amounts::Amounts;
use crate::error::AppError;
use crate::supply::Supply;

/// What a dinner took of one food.
#[derive(Debug, Clone, PartialEq)]
pub struct Eaten {
    pub day: Date,
    pub key: String,
    pub name: String,
    /// Monday of the list where it was ticked; none for food from the kitchen.
    pub week: Option<Date>,
    pub part: Part,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub supply: Supply,
    /// What of it was from food that is kept apart.
    pub kept: Vec<Kept>,
    /// The day it was bought for, see `BoughtFor::until`.
    pub until: Date,
    pub use_up: bool,
    pub frozen: bool,
    /// Somebody said since then that none is left, so it does not come back.
    #[serde(default)]
    pub gone: bool,
    /// What the dinner went without, as far as anybody knows: nobody bought it, and nothing
    /// else was there. Not known to version 0.8.
    #[serde(default)]
    pub lacked: Amounts,
}

impl Store {
    pub fn add_eaten(&self, eaten: &Eaten) -> Result<(), AppError> {
        self.db.execute(
            "INSERT OR REPLACE INTO eaten (day, item_key, week, name, part)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                eaten.day.to_string(),
                eaten.key,
                eaten.week.map(|week| week.to_string()).unwrap_or_default(),
                eaten.name,
                written_json(&eaten.part)?,
            ],
        )?;
        Ok(())
    }

    /// What the dinner of this day took, as far as it is written down.
    pub fn eaten_on(&self, day: Date) -> Result<Vec<Eaten>, AppError> {
        Ok(self
            .db
            .prepare_cached(
                "SELECT day, item_key, week, name, part FROM eaten
                 WHERE day = ?1 ORDER BY rowid",
            )?
            .query_map([day.to_string()], read_eaten)?
            .collect::<Result<_, _>>()?)
    }

    /// The dinners that went without some of a food, the first one first.
    pub fn lacked(&self, key: &str) -> Result<Vec<Eaten>, AppError> {
        let mut eaten: Vec<Eaten> = self
            .db
            .prepare_cached(
                "SELECT day, item_key, week, name, part FROM eaten
                 WHERE item_key = ?1 ORDER BY day",
            )?
            .query_map([key], read_eaten)?
            .collect::<Result<_, _>>()?;
        eaten.retain(|eaten| !eaten.part.lacked.is_empty());
        Ok(eaten)
    }

    /// Forgets what the dinners took of a basket, and tells what that was, the last dinner
    /// first.
    pub fn take_eaten_of(&self, week: Date, key: &str) -> Result<Vec<Eaten>, AppError> {
        let eaten = self
            .db
            .prepare_cached(
                "SELECT day, item_key, week, name, part FROM eaten
                 WHERE week = ?1 AND item_key = ?2 ORDER BY day DESC",
            )?
            .query_map([&week.to_string(), key], read_eaten)?
            .collect::<Result<_, _>>()?;
        self.db.execute(
            "DELETE FROM eaten WHERE week = ?1 AND item_key = ?2",
            [&week.to_string(), key],
        )?;
        Ok(eaten)
    }

    /// Nobody has this food any more, or it was never bought: then it does not come back
    /// either. What was from a basket is still known, for when it turns out that nobody
    /// bought that.
    pub fn forget_eaten(&self, key: &str) -> Result<(), AppError> {
        self.db
            .execute("DELETE FROM eaten WHERE item_key = ?1 AND week = ''", [key])?;
        self.db.execute(
            "UPDATE eaten SET part = json_set(part, '$.gone', json('true')) WHERE item_key = ?1",
            [key],
        )?;
        Ok(())
    }

    /// The dinner of this day took nothing, as far as anybody knows.
    pub fn forget_eaten_on(&self, day: Date) -> Result<(), AppError> {
        self.db
            .execute("DELETE FROM eaten WHERE day = ?1", [day.to_string()])?;
        Ok(())
    }

    /// Forgets the dinners before `day`, and those that went without some of a food only
    /// before `lacked`.
    pub fn forget_eaten_before(&self, day: Date, lacked: Date) -> Result<(), AppError> {
        self.db.execute(
            "DELETE FROM eaten WHERE day < ?2
             OR (day < ?1 AND coalesce(json_extract(part, '$.lacked'), '{}') = '{}')",
            [day.to_string(), lacked.to_string()],
        )?;
        Ok(())
    }
}

fn read_eaten(row: &Row<'_>) -> rusqlite::Result<Eaten> {
    let is_ticked = row.get_ref(2)?.as_str().is_ok_and(|week| !week.is_empty());
    Ok(Eaten {
        day: read_date(row, 0)?,
        key: row.get(1)?,
        week: is_ticked.then(|| read_date(row, 2)).transpose()?,
        name: row.get(3)?,
        part: read_json(row, 4)?,
    })
}
