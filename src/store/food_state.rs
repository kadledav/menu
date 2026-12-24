//! All that is known of the food at once, to be put back exactly as it was when a change
//! is taken back and nothing about the food has changed since.

use rusqlite::params_from_iter;
use rusqlite::types::{Value as Column, ValueRef};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::{Store, written_json};
use crate::error::AppError;

/// Without what is only added by hand to the shopping. A table comes after those it
/// refers to.
const TABLES: [&str; 9] = [
    "pantry",
    "eaten",
    "taken_out",
    "bought",
    "purchase",
    "had",
    "brought",
    "put_away",
    "left_food",
];
/// It tells pages apart, not foods.
const REVISION: &str = "revision";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FoodState(Vec<Table>);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Table {
    columns: Vec<String>,
    rows: Vec<Vec<Value>>,
}

impl FoodState {
    /// The same for the same food, whatever its revisions are.
    pub fn digest(&self) -> Result<String, AppError> {
        let mut plain = self.clone();
        for table in &mut plain.0 {
            if let Some(revision) = table.column(REVISION) {
                table
                    .rows
                    .iter_mut()
                    .for_each(|row| row[revision] = Value::Null);
            }
        }
        Ok(hex::encode(Sha256::digest(written_json(&plain)?)))
    }
}

impl Table {
    fn column(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|column| column == name)
    }
}

impl Store {
    pub fn food_state(&self) -> Result<FoodState, AppError> {
        let tables = TABLES.iter().map(|table| self.table(table));
        Ok(FoodState(tables.collect::<Result<_, _>>()?))
    }

    /// Puts back what was there, in the same version of the app. To be run atomically.
    pub fn put_back_food(&self, state: &FoodState) -> Result<(), AppError> {
        let now = self.food_state()?;
        for table in TABLES.iter().rev() {
            self.db.execute(&format!("DELETE FROM {table}"), [])?;
        }
        for ((name, table), now) in TABLES.iter().zip(&state.0).zip(&now.0) {
            let places = vec!["?"; table.columns.len()].join(", ");
            let columns = table.columns.join(", ");
            let sql = format!("INSERT INTO {name} ({columns}) VALUES ({places})");
            let mut insert = self.db.prepare_cached(&sql)?;
            for row in &table.rows {
                let mut row = row.clone();
                if let Some(revision) = table.column(REVISION) {
                    row[revision] = self.next_revision(&row, now, revision)?.into();
                }
                insert.execute(params_from_iter(row.iter().map(to_column)))?;
            }
        }
        Ok(())
    }

    /// The revision a food gets when it is put back as `row`: a page that shows it as it
    /// is `now` must not change it. A change that can be taken back only from the old
    /// revision goes with it.
    fn next_revision(&self, row: &[Value], now: &Table, revision: usize) -> Result<i64, AppError> {
        let old = row[revision].as_i64().unwrap_or_default();
        let known = now.rows.iter().find(|known| known[0] == row[0]);
        let is_other = |(at, value): (usize, &Value)| at != revision && *value != row[at];
        let new = match known {
            Some(known) if !known.iter().enumerate().any(is_other) => {
                known[revision].as_i64().unwrap_or(old)
            }
            Some(known) => known[revision].as_i64().unwrap_or(old).max(old) + 1,
            None => old + 1,
        };
        self.db.execute(
            "UPDATE home_before SET left_at = ?3 WHERE food = ?1 AND left_at = ?2",
            [row[0].as_i64().unwrap_or_default(), old, new],
        )?;
        Ok(new)
    }

    fn table(&self, name: &str) -> Result<Table, AppError> {
        let mut rows = self
            .db
            .prepare_cached(&format!("SELECT * FROM {name} ORDER BY rowid"))?;
        let columns: Vec<String> = rows.column_names().map(str::to_owned).collect();
        let width = columns.len();
        let rows = rows.query_map([], |row| {
            (0..width)
                .map(|at| {
                    Ok(match row.get_ref(at)? {
                        ValueRef::Integer(number) => number.into(),
                        ValueRef::Text(_) => row.get::<_, String>(at)?.into(),
                        // None of these tables has any other.
                        ValueRef::Null | ValueRef::Real(_) | ValueRef::Blob(_) => Value::Null,
                    })
                })
                .collect::<rusqlite::Result<Vec<Value>>>()
        })?;
        let rows = rows.collect::<Result<_, _>>()?;
        Ok(Table { columns, rows })
    }
}

fn to_column(value: &Value) -> Column {
    match value {
        Value::String(text) => text.clone().into(),
        value => value.as_i64().map_or(Column::Null, Column::Integer),
    }
}
