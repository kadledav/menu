//! What phones said is always at home, and the way back from it.

use rusqlite::{OptionalExtension, params};

use super::{BoughtFor, Store, read_bought_for};
use crate::error::AppError;
use crate::food::Food;

/// What was known of a food at home.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Known {
    /// Nothing: it was not at home.
    Nothing,
    /// It is there until somebody removes it.
    Always,
    For(BoughtFor),
}

impl Store {
    /// The food is at home until somebody removes it. `before` is what was known
    /// of it, to be put back when the change `mark` is taken back.
    pub fn set_always_home(
        &self,
        mark: &str,
        name: &str,
        food: &Food,
        before: Known,
    ) -> Result<(), AppError> {
        let is_there = matches!(before, Known::For(left) if left.dinners > 0);
        self.keep_in_pantry(name, food, is_there)?;
        let bought_for = match before {
            Known::For(bought_for) => Some(bought_for),
            Known::Nothing | Known::Always => None,
        };
        self.db.execute(
            "INSERT OR REPLACE INTO always_home (mark, food, was_there, since, dinners, until)
             SELECT ?1, id, ?3, ?4, ?5, ?6 FROM pantry WHERE name_key = ?2",
            params![
                mark,
                food.key(),
                before != Known::Nothing,
                bought_for.map(|bought_for| bought_for.since.to_string()),
                bought_for.map(|bought_for| bought_for.dinners),
                bought_for.map(|bought_for| bought_for.until.to_string()),
            ],
        )?;
        Ok(())
    }

    /// Takes the change `mark` back. While another phone says the same, the food
    /// stays; when nobody does, it is as it was before the first of them. Tells
    /// whether there was such a change.
    pub fn unset_always_home(&self, mark: &str) -> Result<bool, AppError> {
        let said = self
            .db
            .prepare_cached(
                "SELECT rowid, food, was_there, since, dinners, until FROM always_home
                 WHERE mark = ?1",
            )?
            .query_row([mark], |row| {
                let known = match (row.get(2)?, read_bought_for(row, 3)?) {
                    (false, _) => Known::Nothing,
                    (true, None) => Known::Always,
                    (true, Some(bought_for)) => Known::For(bought_for),
                };
                Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, known))
            })
            .optional()?;
        let Some((number, food, before)) = said else {
            return Ok(false);
        };
        let next: Option<i64> = self
            .db
            .prepare_cached("SELECT min(rowid) FROM always_home WHERE food = ?1 AND rowid <> ?2")?
            .query_row([food, number], |row| row.get(0))?;
        match (next, before) {
            // Whoever said it first knew what was there before.
            (Some(next), _) if next > number => {
                self.db.execute(
                    "UPDATE always_home SET (was_there, since, dinners, until) =
                         (SELECT was_there, since, dinners, until FROM always_home WHERE rowid = ?2)
                     WHERE rowid = ?1",
                    [next, number],
                )?;
            }
            (Some(_), _) | (None, Known::Always) => {}
            // Unless somebody has changed it since.
            (None, Known::Nothing) => {
                self.db
                    .execute("DELETE FROM pantry WHERE id = ?1 AND until IS NULL", [food])?;
            }
            (None, Known::For(bought_for)) => {
                self.db.execute(
                    "UPDATE pantry SET since = ?2, dinners = ?3, until = ?4, revision = revision + 1
                     WHERE id = ?1 AND until IS NULL",
                    params![
                        food,
                        bought_for.since.to_string(),
                        bought_for.dinners,
                        bought_for.until.to_string()
                    ],
                )?;
            }
        }
        self.db
            .execute("DELETE FROM always_home WHERE rowid = ?1", [number])?;
        Ok(true)
    }
}
