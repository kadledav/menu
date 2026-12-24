//! What was known of a food at home before a phone changed it from the shopping
//! list, and the way back to it.

use jiff::civil::Date;
use rusqlite::params;

use super::{Known, Store, written};
use crate::error::AppError;
use crate::food::Food;

impl Store {
    /// Runs a `change` of a food at home, made by the change `mark` of a phone, and
    /// notes what was known of the food before.
    pub fn change_home(
        &self,
        mark: &str,
        food: &Food,
        change: impl FnOnce(&Self) -> Result<(), AppError>,
    ) -> Result<(), AppError> {
        let key = food.key();
        self.db.execute(
            "INSERT OR REPLACE INTO home_before
                 (mark, item_key, food, name, since, until, dinners, amounts, measured, use_up,
                  frozen, kept)
             SELECT ?1, asked.item_key, id, name, since, until, dinners, amounts, measured,
                    use_up, frozen, kept
             FROM (SELECT ?2 AS item_key) asked LEFT JOIN pantry ON name_key = asked.item_key",
            [mark, &key],
        )?;
        change(self)?;
        self.db.execute(
            "UPDATE home_before SET left_at = (SELECT revision FROM pantry WHERE name_key = ?2)
             WHERE mark = ?1 AND item_key = ?2",
            [mark, &key],
        )?;
        Ok(())
    }

    /// Takes the change `mark` back: the foods are as they were before it. When
    /// another phone changed one the same way since, that holds until it is taken back
    /// too; what was changed in any other way stays. No dinner until `today` took of
    /// it, they were cooked without it. Tells whether there was such a change.
    pub fn take_back_at_home(&self, mark: &str, today: Date) -> Result<bool, AppError> {
        let changed: Vec<(i64, String)> = self
            .db
            .prepare_cached("SELECT rowid, item_key FROM home_before WHERE mark = ?1")?
            .query_map([mark], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?;
        for (number, key) in &changed {
            let next: Option<i64> = self
                .db
                .prepare_cached(
                    "SELECT min(rowid) FROM home_before WHERE item_key = ?1 AND rowid > ?2",
                )?
                .query_row(params![key, number], |row| row.get(0))?;
            match next {
                // Whoever changed it later may take it back as well.
                Some(next) => {
                    self.db.execute(
                        "UPDATE home_before
                         SET (food, name, since, until, dinners, amounts, measured, use_up,
                              frozen, kept) =
                             (SELECT food, name, since, until, dinners, amounts, measured, use_up,
                                     frozen, kept
                              FROM home_before WHERE rowid = ?2)
                         WHERE rowid = ?1",
                        [next, *number],
                    )?;
                }
                None => self.put_back(*number, key, today)?,
            }
            self.db
                .execute("DELETE FROM home_before WHERE rowid = ?1", [number])?;
        }
        Ok(!changed.is_empty())
    }

    fn put_back(&self, number: i64, key: &str, today: Date) -> Result<(), AppError> {
        let sql = "SELECT left_at IS (SELECT revision FROM pantry WHERE name_key = ?2)
                   FROM home_before WHERE rowid = ?1";
        let is_as_left: bool = self
            .db
            .query_row(sql, params![number, key], |row| row.get(0))?;
        if !is_as_left {
            return Ok(());
        }
        self.db.execute(
            "DELETE FROM pantry WHERE name_key = ?2
             AND (SELECT name IS NULL FROM home_before WHERE rowid = ?1)",
            params![number, key],
        )?;
        self.db.execute(
            "INSERT INTO pantry (id, name, name_key, since, until, dinners, amounts, measured,
                                 use_up, frozen, kept)
             SELECT food, name, item_key, max(since, ?2), until, dinners, amounts, measured, use_up,
                    frozen, kept
             FROM home_before WHERE rowid = ?1 AND name IS NOT NULL
             ON CONFLICT (name_key) DO UPDATE
             SET since = excluded.since, until = excluded.until, dinners = excluded.dinners,
                 amounts = excluded.amounts, measured = excluded.measured,
                 use_up = excluded.use_up, frozen = excluded.frozen, kept = excluded.kept,
                 revision = revision + 1",
            params![number, today.to_string()],
        )?;
        Ok(())
    }

    /// Nobody says any more that the food with this number in the pantry is there always.
    /// Whoever takes back that it has to be bought finds it as it was `before` that.
    pub(super) fn not_always_before(&self, food: i64, before: &Known) -> Result<(), AppError> {
        let left = match before {
            Known::Always => return Ok(()),
            Known::Nothing => None,
            Known::For(left) => Some(left),
        };
        self.db.execute(
            "UPDATE home_before
             SET name = iif(?2 IS NULL, NULL, name), since = ?2, until = ?3, dinners = ?4,
                 amounts = ?5, measured = ?6
             WHERE food = ?1 AND name IS NOT NULL AND until IS NULL",
            params![
                food,
                left.map(|left| left.since.to_string()),
                left.map(|left| left.until.to_string()),
                left.map(|left| left.supply.dinners),
                left.map(|left| written(&left.supply.amounts)).transpose()?,
                left.map(|left| left.supply.measured),
            ],
        )?;
        Ok(())
    }

    /// Food that was at home for good until somebody said on the shopping list that it
    /// is to be bought: its name.
    pub fn always_before(&self) -> Result<Vec<(String, Food)>, AppError> {
        Ok(self
            .db
            .prepare_cached(
                "SELECT name, item_key FROM home_before
                 WHERE name IS NOT NULL AND until IS NULL AND left_at IS NULL",
            )?
            .query_map([], |row| {
                Ok((row.get(0)?, Food::from_key(&row.get::<_, String>(1)?)))
            })?
            .collect::<Result<_, _>>()?)
    }

    /// The changes of this food cannot be taken back any more.
    pub fn forget_before(&self, food: &Food) -> Result<(), AppError> {
        self.db
            .execute("DELETE FROM home_before WHERE item_key = ?1", [food.key()])?;
        Ok(())
    }
}
