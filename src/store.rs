//! Everything the app remembers, in one SQLite file. The only module with SQL.

use std::collections::HashSet;
use std::path::Path;

use jiff::civil::Date;
use rusqlite::types::Type;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::text::{fold, stems};

const SCHEMA_VERSION: i64 = 1;

#[derive(Debug)]
pub struct Store {
    db: Connection,
}

/// Who eats: decides the portions and whether children must like the meal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Who {
    Two,
    Family,
    Nobody,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MealData {
    pub name: String,
    /// Portions the ingredients are written for.
    pub servings: u32,
    pub minutes: Option<u32>,
    pub kids_eat: bool,
    /// One ingredient per line, as typed.
    pub ingredients: String,
    pub steps: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Meal {
    pub id: i64,
    #[serde(flatten)]
    pub data: MealData,
}

#[derive(Debug, Clone, Copy)]
pub struct PlanDay {
    pub date: Date,
    pub who: Who,
    pub meal_id: Option<i64>,
    pub locked: bool,
}

#[derive(Debug, Serialize)]
pub struct PantryItem {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Settings {
    pub portions_two: u32,
    pub portions_family: u32,
}

impl Settings {
    pub fn portions(&self, who: Who) -> u32 {
        match who {
            Who::Two => self.portions_two,
            Who::Family => self.portions_family,
            Who::Nobody => 0,
        }
    }
}

impl Who {
    fn as_str(self) -> &'static str {
        match self {
            Self::Two => "two",
            Self::Family => "family",
            Self::Nobody => "nobody",
        }
    }

    fn from_column(text: &str) -> Self {
        match text {
            "family" => Self::Family,
            "nobody" => Self::Nobody,
            _ => Self::Two,
        }
    }
}

impl MealData {
    fn checked(&self) -> Result<Self, AppError> {
        let name = self.name.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() || name.chars().count() > 120 {
            return Err(AppError::invalid("Název jídla musí mít 1 až 120 znaků."));
        }
        if !(1..=50).contains(&self.servings) {
            return Err(AppError::invalid("Počet porcí musí být 1 až 50."));
        }
        if self
            .minutes
            .is_some_and(|minutes| !(1..=1440).contains(&minutes))
        {
            return Err(AppError::invalid("Doba přípravy musí být 1 až 1440 minut."));
        }
        if self.ingredients.len() > 20_000 || self.steps.len() > 50_000 {
            return Err(AppError::invalid("Recept je příliš dlouhý."));
        }
        Ok(Self {
            name,
            ingredients: self.ingredients.trim().to_owned(),
            steps: self.steps.trim().to_owned(),
            ..self.clone()
        })
    }
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, AppError> {
        Self::prepare(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Self, AppError> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(db: Connection) -> Result<Self, AppError> {
        // A small page cache: the whole database is a few hundred kilobytes.
        db.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA cache_size = -512;",
        )?;
        let version: i64 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        match version {
            0 => db.execute_batch(&format!(
                "BEGIN; {} PRAGMA user_version = {SCHEMA_VERSION}; COMMIT;",
                include_str!("schema.sql")
            ))?,
            SCHEMA_VERSION => {}
            newer => {
                return Err(AppError::Internal(format!(
                    "database version {newer} is newer than this app"
                )));
            }
        }
        Ok(Self { db })
    }

    /// Runs `work` so that either all its changes are kept or none.
    pub fn atomically<T>(
        &self,
        work: impl FnOnce(&Self) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        let transaction = self.db.unchecked_transaction()?;
        let result = work(self)?;
        transaction.commit()?;
        Ok(result)
    }

    // ── meals ──────────────────────────────────────────────────────────────

    pub fn meals(&self) -> Result<Vec<Meal>, AppError> {
        let mut meals = self
            .db
            .prepare_cached(
                "SELECT id, name, servings, minutes, kids_eat, ingredients, steps
                 FROM meal WHERE archived = 0",
            )?
            .query_map([], read_meal)?
            .collect::<Result<Vec<_>, _>>()?;
        meals.sort_by_cached_key(|meal| fold(&meal.data.name));
        Ok(meals)
    }

    /// Also finds removed meals, which past days still show.
    pub fn meal(&self, id: i64) -> Result<Meal, AppError> {
        self.db
            .prepare_cached(
                "SELECT id, name, servings, minutes, kids_eat, ingredients, steps
                 FROM meal WHERE id = ?1",
            )?
            .query_row([id], read_meal)
            .optional()?
            .ok_or(AppError::NotFound)
    }

    pub fn has_meal_named(&self, name: &str) -> Result<bool, AppError> {
        self.name_taken(name, None)
    }

    fn name_taken(&self, name: &str, except: Option<i64>) -> Result<bool, AppError> {
        Ok(self
            .db
            .prepare_cached(
                "SELECT 1 FROM meal WHERE archived = 0 AND name_key = ?1 AND id IS NOT ?2",
            )?
            .exists(params![fold(name), except])?)
    }

    pub fn add_meal(&self, data: &MealData) -> Result<i64, AppError> {
        let data = data.checked()?;
        self.refuse_taken_name(&data.name, None)?;
        self.db.execute(
            "INSERT INTO meal (name, name_key, servings, minutes, kids_eat, ingredients, steps)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                data.name,
                fold(&data.name),
                data.servings,
                data.minutes,
                data.kids_eat,
                data.ingredients,
                data.steps
            ],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    pub fn change_meal(&self, id: i64, data: &MealData) -> Result<(), AppError> {
        let data = data.checked()?;
        self.refuse_taken_name(&data.name, Some(id))?;
        let changed = self.db.execute(
            "UPDATE meal SET name = ?2, name_key = ?3, servings = ?4, minutes = ?5,
                             kids_eat = ?6, ingredients = ?7, steps = ?8
             WHERE id = ?1 AND archived = 0",
            params![
                id,
                data.name,
                fold(&data.name),
                data.servings,
                data.minutes,
                data.kids_eat,
                data.ingredients,
                data.steps
            ],
        )?;
        if changed == 0 {
            Err(AppError::NotFound)
        } else {
            Ok(())
        }
    }

    fn refuse_taken_name(&self, name: &str, except: Option<i64>) -> Result<(), AppError> {
        if self.name_taken(name, except)? {
            return Err(AppError::invalid(format!(
                "Jídlo „{name}“ už v seznamu je."
            )));
        }
        Ok(())
    }

    /// Takes a meal off the list and out of the plan from `today` on.
    pub fn remove_meal(&self, id: i64, today: Date) -> Result<(), AppError> {
        let changed = self.db.execute(
            "UPDATE meal SET archived = 1 WHERE id = ?1 AND archived = 0",
            [id],
        )?;
        if changed == 0 {
            return Err(AppError::NotFound);
        }
        self.db.execute(
            "UPDATE plan SET meal_id = NULL, locked = 0 WHERE meal_id = ?1 AND date >= ?2",
            params![id, today.to_string()],
        )?;
        Ok(())
    }

    // ── plan ───────────────────────────────────────────────────────────────

    /// Every planned day, past and future, oldest first.
    pub fn plan(&self) -> Result<Vec<PlanDay>, AppError> {
        Ok(self
            .db
            .prepare_cached("SELECT date, who, meal_id, locked FROM plan ORDER BY date")?
            .query_map([], |row| {
                let date: String = row.get(0)?;
                let who: String = row.get(1)?;
                Ok(PlanDay {
                    date: date.parse().map_err(|error| {
                        rusqlite::Error::FromSqlConversionFailure(0, Type::Text, Box::new(error))
                    })?,
                    who: Who::from_column(&who),
                    meal_id: row.get(2)?,
                    locked: row.get(3)?,
                })
            })?
            .collect::<Result<_, _>>()?)
    }

    pub fn set_day(&self, day: &PlanDay) -> Result<(), AppError> {
        self.db.execute(
            "INSERT INTO plan (date, who, meal_id, locked) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (date) DO UPDATE SET who = ?2, meal_id = ?3, locked = ?4",
            params![
                day.date.to_string(),
                day.who.as_str(),
                day.meal_id,
                day.locked
            ],
        )?;
        Ok(())
    }

    // ── food at home ───────────────────────────────────────────────────────

    pub fn pantry(&self) -> Result<Vec<PantryItem>, AppError> {
        Ok(self
            .db
            .prepare_cached("SELECT id, name FROM pantry ORDER BY name_key")?
            .query_map([], |row| {
                Ok(PantryItem {
                    id: row.get(0)?,
                    name: row.get(1)?,
                })
            })?
            .collect::<Result<_, _>>()?)
    }

    /// Adding something that is already there changes nothing.
    pub fn add_to_pantry(&self, name: &str) -> Result<(), AppError> {
        let name = name.trim();
        let key = stems(name).join(" ");
        if key.is_empty() || name.chars().count() > 80 {
            return Err(AppError::invalid("Název suroviny musí mít 1 až 80 znaků."));
        }
        self.db.execute(
            "INSERT INTO pantry (name, name_key) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
            params![name, key],
        )?;
        Ok(())
    }

    pub fn remove_from_pantry(&self, id: i64) -> Result<(), AppError> {
        self.db.execute("DELETE FROM pantry WHERE id = ?1", [id])?;
        Ok(())
    }

    // ── shopping ───────────────────────────────────────────────────────────

    pub fn bought(&self, week: Date) -> Result<HashSet<String>, AppError> {
        Ok(self
            .db
            .prepare_cached("SELECT item_key FROM bought WHERE week = ?1")?
            .query_map([week.to_string()], |row| row.get(0))?
            .collect::<Result<_, _>>()?)
    }

    pub fn set_bought(&self, week: Date, key: &str, bought: bool) -> Result<(), AppError> {
        let sql = if bought {
            "INSERT INTO bought (week, item_key) VALUES (?1, ?2) ON CONFLICT DO NOTHING"
        } else {
            "DELETE FROM bought WHERE week = ?1 AND item_key = ?2"
        };
        self.db.execute(sql, params![week.to_string(), key])?;
        Ok(())
    }

    // ── settings ───────────────────────────────────────────────────────────

    pub fn settings(&self) -> Result<Settings, AppError> {
        Ok(self.db.query_row(
            "SELECT portions_two, portions_family FROM settings",
            [],
            |row| {
                Ok(Settings {
                    portions_two: row.get(0)?,
                    portions_family: row.get(1)?,
                })
            },
        )?)
    }

    pub fn set_settings(&self, settings: &Settings) -> Result<(), AppError> {
        let allowed = 1..=20;
        if !allowed.contains(&settings.portions_two) || !allowed.contains(&settings.portions_family)
        {
            return Err(AppError::invalid("Počet porcí musí být 1 až 20."));
        }
        self.db.execute(
            "UPDATE settings SET portions_two = ?1, portions_family = ?2",
            params![settings.portions_two, settings.portions_family],
        )?;
        Ok(())
    }

    // ── sessions ───────────────────────────────────────────────────────────

    /// Remembers a login until `expires` and forgets the expired ones.
    pub fn add_session(&self, digest: &str, now: i64, expires: i64) -> Result<(), AppError> {
        self.db
            .execute("DELETE FROM session WHERE expires <= ?1", [now])?;
        self.db.execute(
            "INSERT INTO session (digest, expires) VALUES (?1, ?2)",
            params![digest, expires],
        )?;
        Ok(())
    }

    pub fn has_session(&self, digest: &str, now: i64) -> Result<bool, AppError> {
        Ok(self
            .db
            .prepare_cached("SELECT 1 FROM session WHERE digest = ?1 AND expires > ?2")?
            .exists(params![digest, now])?)
    }

    pub fn remove_session(&self, digest: &str) -> Result<(), AppError> {
        self.db
            .execute("DELETE FROM session WHERE digest = ?1", [digest])?;
        Ok(())
    }
}

fn read_meal(row: &Row<'_>) -> rusqlite::Result<Meal> {
    Ok(Meal {
        id: row.get(0)?,
        data: MealData {
            name: row.get(1)?,
            servings: row.get(2)?,
            minutes: row.get(3)?,
            kids_eat: row.get(4)?,
            ingredients: row.get(5)?,
            steps: row.get(6)?,
        },
    })
}
