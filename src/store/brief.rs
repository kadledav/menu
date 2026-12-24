//! Meals as a list shows them, without their recipes.

use rusqlite::Row;
use serde::Serialize;

use super::tastes::read_taste;
use super::{Store, Taste};
use crate::error::AppError;
use crate::text::fold;

#[derive(Debug, Serialize)]
pub struct BriefMeal {
    pub id: i64,
    pub revision: i64,
    pub tip: bool,
    pub name: String,
    pub minutes: Option<u32>,
    pub kids_eat: bool,
    /// Version of its photo, when it has one.
    pub photo: Option<String>,
    pub taste: Option<Taste>,
    pub has_ingredients: bool,
}

impl Store {
    /// The family's own meals by name.
    pub fn meals_in_brief(&self) -> Result<Vec<BriefMeal>, AppError> {
        self.in_brief(false)
    }

    /// Ideas for new dishes by name.
    pub fn tips_in_brief(&self) -> Result<Vec<BriefMeal>, AppError> {
        self.in_brief(true)
    }

    fn in_brief(&self, tips: bool) -> Result<Vec<BriefMeal>, AppError> {
        let mut meals = self
            .db
            .prepare_cached(
                "SELECT id, revision, tip, name, minutes, kids_eat,
                        (SELECT version FROM photo WHERE meal_id = meal.id),
                        taste, ingredients <> ''
                 FROM meal WHERE archived = 0 AND tip = ?1",
            )?
            .query_map([tips], read_brief)?
            .collect::<Result<Vec<_>, _>>()?;
        meals.sort_by_cached_key(|meal| fold(&meal.name));
        Ok(meals)
    }
}

fn read_brief(row: &Row<'_>) -> rusqlite::Result<BriefMeal> {
    Ok(BriefMeal {
        id: row.get(0)?,
        revision: row.get(1)?,
        tip: row.get(2)?,
        name: row.get(3)?,
        minutes: row.get(4)?,
        kids_eat: row.get(5)?,
        photo: row.get(6)?,
        taste: read_taste(row, 7)?,
        has_ingredients: row.get(8)?,
    })
}
