//! Foods whose names have another key since an older version: what is stored of them gets
//! the key of today. To be run by every new schema.
//!
//! What is not sure is asked about once more. Of two rows that are one food now the list may
//! ask for something that is there, but it never keeps quiet about what is missing.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use jiff::civil::Date;
use rusqlite::params;

use super::{Purchase, Store, Tick, read_optional_date};
use crate::amounts::add;
use crate::error::AppError;
use crate::food::{key_today, keys_today};

/// Tables with the key of a food that are more than notes about it.
const BASKET: &[&str] = &["bought", "purchase"];

/// A table with the column `item_key`.
struct Notes {
    table: String,
    columns: Vec<String>,
}

/// A food at home, as much of it as says which of two rows stays.
struct AtHome {
    id: i64,
    key: String,
    until: Option<Date>,
    revision: i64,
}

impl Store {
    /// From a database of this schema.
    pub(super) fn rename_foods(&self, schema: i64) -> Result<(), AppError> {
        self.rename_basket(schema)?;
        self.rename_home(schema)?;
        let notes = self.notes_of_foods()?;
        notes
            .iter()
            .try_for_each(|notes| self.rename_notes(notes, schema))
    }

    /// Found by themselves, so that no new table is forgotten.
    fn notes_of_foods(&self) -> Result<Vec<Notes>, AppError> {
        let sql = "SELECT t.name, c.name FROM sqlite_schema t JOIN pragma_table_info(t.name) c
                   WHERE t.type = 'table'";
        let mut tables: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut query = self.db.prepare(sql)?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            tables.entry(row.get(0)?).or_default().push(row.get(1)?);
        }
        tables.retain(|table, columns| {
            !BASKET.contains(&table.as_str()) && columns.iter().any(|column| column == "item_key")
        });
        let notes = tables.into_iter();
        let notes = notes.map(|(table, columns)| Notes { table, columns });
        Ok(notes.collect())
    }

    /// Where nobody knows the name they go to every food that the key meant. The first of
    /// two about one food stays.
    fn rename_notes(&self, notes: &Notes, schema: i64) -> Result<(), AppError> {
        let Notes { table, columns } = notes;
        let name = match columns.iter().any(|column| column == "name") {
            true => "name",
            false => "NULL",
        };
        let rows: Vec<(i64, String, Option<String>)> = self
            .db
            .prepare(&format!(
                "SELECT rowid, item_key, {name} FROM {table} ORDER BY rowid"
            ))?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<Result<_, _>>()?;
        let others = columns.iter().filter(|column| *column != "item_key");
        let others: String = others.map(|column| format!(", {column}")).collect();
        let copy = format!(
            "INSERT OR IGNORE INTO {table} (item_key{others})
             SELECT ?2{others} FROM {table} WHERE rowid = ?1"
        );
        let rename = format!("UPDATE OR IGNORE {table} SET item_key = ?2 WHERE rowid = ?1");
        let forget = format!("DELETE FROM {table} WHERE rowid = ?1");
        for (row, key, name) in rows {
            let keys = match name {
                Some(name) => vec![key_today(&key, &name, schema)],
                None => keys_today(&key, schema),
            };
            for other in keys.iter().skip(1) {
                self.db.execute(&copy, params![row, other])?;
            }
            let Some(new) = keys.first().filter(|new| **new != key) else {
                continue;
            };
            if self.db.execute(&rename, params![row, new])? == 0 {
                self.db.execute(&forget, [row])?;
            }
        }
        Ok(())
    }

    /// Of two rows about one food that is there only for some dinners rather than the one
    /// that is there always, and the one that keeps longer.
    fn rename_home(&self, schema: i64) -> Result<(), AppError> {
        let mut foods: BTreeMap<String, Vec<AtHome>> = BTreeMap::new();
        let mut query = self
            .db
            .prepare("SELECT id, name_key, name, until, revision FROM pantry ORDER BY id")?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let key: String = row.get(1)?;
            let name: String = row.get(2)?;
            let new = key_today(&key, &name, schema);
            foods.entry(new).or_default().push(AtHome {
                id: row.get(0)?,
                key,
                until: read_optional_date(row, 3)?,
                revision: row.get(4)?,
            });
        }
        let rename = "UPDATE pantry SET name_key = ?2, revision = ?3 WHERE id = ?1";
        for (key, mut same) in foods {
            same.sort_by_key(|food| (food.until.is_none(), Reverse(food.until)));
            let newest = same.iter().map(|food| food.revision).max().unwrap_or(1);
            let is_one = same.len() == 1;
            let mut same = same.into_iter();
            let Some(stays) = same.next() else { continue };
            if is_one && stays.key == key {
                continue;
            }
            for food in same {
                self.db
                    .execute("DELETE FROM pantry WHERE id = ?1", [food.id])?;
                self.db.execute(
                    "UPDATE always_home SET food = ?2 WHERE food = ?1",
                    [food.id, stays.id],
                )?;
            }
            // What was said of only one of them before cannot be put back on both.
            let revision = newest + i64::from(!is_one);
            self.db.execute(rename, params![stays.id, key, revision])?;
        }
        Ok(())
    }

    /// Ticks of what is one food now become one, for what both of them were.
    fn rename_basket(&self, schema: i64) -> Result<(), AppError> {
        let ticks = self.ticks()?;
        let mut keys: BTreeMap<(Date, String), String> = BTreeMap::new();
        for tick in &ticks {
            let new = key_today(&tick.key, &tick.name, schema);
            keys.insert((tick.week, tick.key.clone()), new);
        }
        if keys.iter().all(|((_, old), new)| old == new) {
            return Ok(());
        }
        let purchases = self.purchases()?;
        // The purchases go with the ticks.
        self.db.execute("DELETE FROM bought", [])?;
        let mut merged: BTreeMap<(Date, String), Tick> = BTreeMap::new();
        for tick in ticks {
            let key = keys[&(tick.week, tick.key.clone())].clone();
            let place = (tick.week, key.clone());
            match merged.get_mut(&place) {
                Some(same) => merge(same, &tick),
                None => {
                    merged.insert(place, Tick { key, ..tick });
                }
            }
        }
        merged.values().try_for_each(|tick| self.set_tick(tick))?;
        for Purchase {
            week,
            key,
            mark,
            mut seen,
        } in purchases
        {
            let key = keys[&(week, key)].clone();
            if let Some(known) = seen.as_mut().and_then(|seen| seen.get_mut("key")) {
                *known = key.as_str().into();
            }
            self.add_purchase(&Purchase {
                week,
                key,
                mark,
                seen,
            })?;
        }
        Ok(())
    }
}

/// Counts the amounts of both, for the dinners from the earlier day on: what those took is
/// taken off, and meat is as old as the older one.
fn merge(tick: &mut Tick, other: &Tick) {
    add(&mut tick.amounts, &other.amounts);
    tick.since = tick.since.min(other.since);
    tick.dinners = tick.dinners.max(other.dinners);
    let days = [tick.last_dinner, other.last_dinner];
    tick.last_dinner = days.into_iter().flatten().min();
}

#[cfg(test)]
mod tests;
