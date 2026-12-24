//! What phones add to the shopping by hand and where things are in the shop.

use std::collections::HashMap;

use jiff::civil::Date;
use rusqlite::{OptionalExtension, params};

use super::{Store, read_amounts, written};
use crate::amounts::Amounts;
use crate::error::AppError;

/// Something to buy, or bought, that somebody added by hand.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnItem {
    pub id: String,
    /// Equal for the same thing written in different ways, see `food`.
    pub key: String,
    pub name: String,
    /// Empty when none was written.
    pub amounts: Amounts,
    /// Somebody took it off the list.
    pub is_removed: bool,
    /// Those who bought it, in the order they said so.
    pub purchases: Vec<OwnPurchase>,
}

/// A tick of such a thing.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnPurchase {
    /// The change that made it.
    pub mark: String,
    /// How much of the thing the phone showed.
    pub amounts: Amounts,
    /// It was not bought: somebody said that this time they have it.
    pub had: bool,
}

impl Store {
    /// In the order they were added, the removed ones too.
    pub fn own_items(&self) -> Result<Vec<OwnItem>, AppError> {
        let mut purchases: HashMap<String, Vec<OwnPurchase>> = HashMap::new();
        let mut query = self
            .db
            .prepare_cached("SELECT own_id, mark, amounts, had FROM own_purchase ORDER BY rowid")?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            purchases.entry(row.get(0)?).or_default().push(OwnPurchase {
                mark: row.get(1)?,
                amounts: read_amounts(row, 2)?,
                had: row.get(3)?,
            });
        }
        Ok(self
            .db
            .prepare_cached(
                "SELECT id, item_key, name, amounts, removed IS NOT NULL
                 FROM own_item ORDER BY rowid",
            )?
            .query_map([], |row| {
                let id: String = row.get(0)?;
                Ok(OwnItem {
                    purchases: purchases.remove(&id).unwrap_or_default(),
                    id,
                    key: row.get(1)?,
                    name: row.get(2)?,
                    amounts: read_amounts(row, 3)?,
                    is_removed: row.get(4)?,
                })
            })?
            .collect::<Result<_, _>>()?)
    }

    /// Adds it with its purchases.
    pub fn add_own(&self, item: &OwnItem) -> Result<(), AppError> {
        self.db.execute(
            "INSERT INTO own_item (id, item_key, name, amounts) VALUES (?1, ?2, ?3, ?4)",
            params![item.id, item.key, item.name, written(&item.amounts)?],
        )?;
        let mut purchases = item.purchases.iter();
        purchases.try_for_each(|purchase| self.buy_own(&item.id, purchase))
    }

    /// Notes that somebody bought the item, also when it was removed.
    pub fn buy_own(&self, id: &str, purchase: &OwnPurchase) -> Result<(), AppError> {
        self.db
            .execute("UPDATE own_item SET removed = NULL WHERE id = ?1", [id])?;
        self.db.execute(
            "INSERT OR REPLACE INTO own_purchase (own_id, mark, amounts, had)
             VALUES (?1, ?2, ?3, ?4)",
            params![id, purchase.mark, written(&purchase.amounts)?, purchase.had],
        )?;
        Ok(())
    }

    /// Takes one purchase of the item back.
    pub fn unbuy_own(&self, id: &str, mark: &str) -> Result<(), AppError> {
        self.db.execute(
            "DELETE FROM own_purchase WHERE own_id = ?1 AND mark = ?2",
            [id, mark],
        )?;
        Ok(())
    }

    /// Writes the item over, but for its purchases. It is on the list again
    /// when it was removed.
    pub fn change_own(&self, item: &OwnItem) -> Result<(), AppError> {
        self.db.execute(
            "UPDATE own_item SET item_key = ?2, name = ?3, amounts = ?4, removed = NULL
             WHERE id = ?1",
            params![item.id, item.key, item.name, written(&item.amounts)?],
        )?;
        Ok(())
    }

    /// Takes the item off the list, see `forget_removed_own`.
    pub fn remove_own(&self, id: &str, today: Date) -> Result<(), AppError> {
        self.db.execute(
            "UPDATE own_item SET removed = ?2 WHERE id = ?1",
            params![id, today.to_string()],
        )?;
        Ok(())
    }

    /// For good, once it was put away.
    pub fn forget_own(&self, id: &str) -> Result<(), AppError> {
        self.db
            .execute("DELETE FROM own_item WHERE id = ?1", [id])?;
        Ok(())
    }

    // ── names added before ─────────────────────────────────────────────────

    pub fn count_own_name(&self, key: &str, name: &str, today: Date) -> Result<(), AppError> {
        self.db.execute(
            "INSERT INTO own_name (item_key, name, times, last) VALUES (?1, ?2, 1, ?3)
             ON CONFLICT (item_key) DO UPDATE
             SET name = excluded.name, times = times + 1, last = excluded.last",
            params![key, name, today.to_string()],
        )?;
        Ok(())
    }

    /// One use of the name was a mistake.
    pub fn uncount_own_name(&self, key: &str) -> Result<(), AppError> {
        self.db.execute(
            "UPDATE own_name SET times = times - 1 WHERE item_key = ?1",
            [key],
        )?;
        self.db
            .execute("DELETE FROM own_name WHERE times <= 0", [])?;
        Ok(())
    }

    /// Keys and names, the most usual ones first.
    pub fn own_names(&self, most: u32) -> Result<Vec<(String, String)>, AppError> {
        Ok(self
            .db
            .prepare_cached(
                "SELECT item_key, name FROM own_name ORDER BY times DESC, last DESC, name LIMIT ?1",
            )?
            .query_map([most], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?)
    }

    // ── departments ────────────────────────────────────────────────────────

    /// The code of the department by the key of the thing.
    pub fn placements(&self) -> Result<HashMap<String, String>, AppError> {
        Ok(self
            .db
            .prepare_cached("SELECT item_key, department FROM placement")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?)
    }

    pub fn place(&self, key: &str, department: &str) -> Result<(), AppError> {
        self.db.execute(
            "INSERT OR REPLACE INTO placement (item_key, department) VALUES (?1, ?2)",
            [key, department],
        )?;
        Ok(())
    }

    // ── changes sent by phones ─────────────────────────────────────────────

    /// Says whether the change comes for the first time.
    pub fn note_change(&self, id: &str, today: Date) -> Result<bool, AppError> {
        let noted = self.db.execute(
            "INSERT INTO sent_change (id, day) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
            params![id, today.to_string()],
        )?;
        Ok(noted > 0)
    }

    /// The number of the last change.
    pub fn last_change(&self) -> Result<i64, AppError> {
        let sql = "SELECT ifnull(max(number), 0) FROM sent_change";
        Ok(self
            .db
            .prepare_cached(sql)?
            .query_row([], |row| row.get(0))?)
    }

    /// Notes that what this tick bought left the basket for good.
    pub fn note_put_away(&self, mark: &str, name: &str, today: Date) -> Result<(), AppError> {
        self.db.execute(
            "INSERT OR REPLACE INTO put_away (mark, name, day) VALUES (?1, ?2, ?3)",
            params![mark, name, today.to_string()],
        )?;
        Ok(())
    }

    /// The name of the thing the tick bought, when it is put away.
    pub fn put_away(&self, mark: &str) -> Result<Option<String>, AppError> {
        Ok(self
            .db
            .prepare_cached("SELECT name FROM put_away WHERE mark = ?1")?
            .query_row([mark], |row| row.get(0))
            .optional()?)
    }

    /// Forgets the changes and the removed items from before `date`, and so it
    /// does with what somebody had at home then. No phone is without a connection
    /// that long.
    pub fn forget_changes_before(&self, date: Date) -> Result<(), AppError> {
        for sql in [
            "DELETE FROM sent_change WHERE day < ?1",
            "DELETE FROM own_item WHERE removed < ?1",
            "DELETE FROM put_away WHERE day < ?1",
            "DELETE FROM brought WHERE day < ?1",
        ] {
            self.db.execute(sql, [date.to_string()])?;
        }
        // Of these only the day of the change is known.
        for sql in [
            "DELETE FROM own_item WHERE
                 (SELECT min(had AND NOT EXISTS (SELECT 1 FROM sent_change WHERE id = mark))
                  FROM own_purchase WHERE own_id = own_item.id)",
            "DELETE FROM had WHERE NOT EXISTS (SELECT 1 FROM sent_change WHERE id = mark)",
            "DELETE FROM always_home WHERE NOT EXISTS (SELECT 1 FROM sent_change WHERE id = mark)",
            "DELETE FROM home_before WHERE NOT EXISTS (SELECT 1 FROM sent_change WHERE id = mark)",
        ] {
            self.db.execute(sql, [])?;
        }
        Ok(())
    }
}
