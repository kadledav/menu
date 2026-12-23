//! Photos of the meals.

use rusqlite::{MAIN_DB, OptionalExtension, params};

use super::Store;
use crate::error::AppError;
use crate::photo::{Photo, Size};

/// A stored photo without its content.
#[derive(Debug)]
pub struct StoredPhoto {
    pub version: String,
    pub bytes: usize,
}

impl Size {
    fn column(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Large => "large",
        }
    }
}

impl Store {
    /// Gives a meal its photo in place of the one it has, which must be the
    /// one the change was made from. To be run atomically.
    pub fn set_photo(
        &self,
        meal_id: i64,
        shown: Option<&str>,
        photo: &Photo<'_>,
    ) -> Result<String, AppError> {
        if !self.offers_meal(meal_id)? {
            return Err(AppError::NotFound);
        }
        let version = photo.version();
        if !self.may_change_photo(meal_id, shown, Some(&version))? {
            return Ok(version);
        }
        self.db.execute(
            "INSERT OR REPLACE INTO photo (meal_id, version, small, large)
             VALUES (?1, ?2, ?3, ?4)",
            params![meal_id, version, photo.small, photo.large],
        )?;
        Ok(version)
    }

    /// Fails when the photo is not the one the page showed. To be run
    /// atomically.
    pub fn remove_photo(&self, meal_id: i64, shown: Option<&str>) -> Result<(), AppError> {
        if self.may_change_photo(meal_id, shown, None)? {
            self.forget_photo(meal_id)?;
        }
        Ok(())
    }

    /// Compares the photo with the one the page showed. Is there anything to
    /// do? Not when somebody already did the same, perhaps this very request
    /// whose answer got lost.
    fn may_change_photo(
        &self,
        meal_id: i64,
        shown: Option<&str>,
        wanted: Option<&str>,
    ) -> Result<bool, AppError> {
        let stored = match self.photo(meal_id, Size::Small) {
            Ok(photo) => Some(photo.version),
            Err(AppError::NotFound) => None,
            Err(error) => return Err(error),
        };
        if stored.as_deref() == wanted {
            Ok(false)
        } else if stored.as_deref() == shown {
            Ok(true)
        } else {
            Err(AppError::conflict("Fotku mezitím změnil někdo jiný."))
        }
    }

    /// For a meal that goes away.
    pub(super) fn forget_photo(&self, meal_id: i64) -> Result<(), AppError> {
        self.db
            .execute("DELETE FROM photo WHERE meal_id = ?1", [meal_id])?;
        Ok(())
    }

    pub fn photo(&self, meal_id: i64, size: Size) -> Result<StoredPhoto, AppError> {
        let column = size.column();
        self.db
            .prepare_cached(&format!(
                "SELECT version, length({column}) FROM photo WHERE meal_id = ?1"
            ))?
            .query_row([meal_id], |row| {
                Ok(StoredPhoto {
                    version: row.get(0)?,
                    bytes: row.get::<_, u32>(1)? as usize,
                })
            })
            .optional()?
            .ok_or(AppError::NotFound)
    }

    /// The part of a photo that begins at `start` and is at most `limit` long.
    /// Fails when the photo is not at `version` any more.
    pub fn photo_part(
        &self,
        meal_id: i64,
        size: Size,
        version: &str,
        start: usize,
        limit: usize,
    ) -> Result<Vec<u8>, AppError> {
        let stored = self.photo(meal_id, size)?;
        if stored.version != version {
            return Err(AppError::NotFound);
        }
        let mut part = vec![0; limit.min(stored.bytes.saturating_sub(start))];
        self.db
            .blob_open(MAIN_DB, "photo", size.column(), meal_id, true)?
            .read_at_exact(&mut part, start)?;
        Ok(part)
    }
}
