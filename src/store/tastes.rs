//! How often the household wants each of its meals.

use rusqlite::types::Type;
use rusqlite::{Row, params};
use serde::{Deserialize, Serialize};

use super::Store;
use crate::error::AppError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Taste {
    Often,
    Sometimes,
    /// It stays among the recipes and is never offered.
    Never,
}

impl Taste {
    const ALL: [Self; 3] = [Self::Often, Self::Sometimes, Self::Never];

    fn as_str(self) -> &'static str {
        match self {
            Self::Often => "often",
            Self::Sometimes => "sometimes",
            Self::Never => "never",
        }
    }
}

impl Store {
    /// That is no change of the recipe: neither a page that is just editing it nor
    /// an import has to know of it.
    pub fn set_taste(&self, meal_id: i64, taste: Option<Taste>) -> Result<(), AppError> {
        self.db.execute(
            "UPDATE meal SET taste = ?2 WHERE id = ?1",
            params![meal_id, taste.map(Taste::as_str)],
        )?;
        Ok(())
    }
}

pub(super) fn read_taste(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<Taste>> {
    let text: Option<String> = row.get(column)?;
    let Some(text) = text else {
        return Ok(None);
    };
    let known = Taste::ALL.into_iter().find(|taste| taste.as_str() == text);
    known.map(Some).ok_or_else(|| {
        let problem = format!("unknown taste {text}");
        rusqlite::Error::FromSqlConversionFailure(column, Type::Text, problem.into())
    })
}
