//! The photo of a meal: two JPEGs that the browser has already made small.

use sha2::{Digest, Sha256};

use crate::error::AppError;

/// Most bytes of the photo and of its thumbnail.
const MAX_LARGE: usize = 600 * 1024;
const MAX_SMALL: usize = 40 * 1024;
pub const MAX_UPLOAD: usize = MAX_SMALL + MAX_LARGE;

/// What every JPEG file begins with.
const JPEG: &[u8] = &[0xff, 0xd8, 0xff];

#[derive(Debug, Clone, Copy)]
pub enum Size {
    Small,
    Large,
}

#[derive(Debug)]
pub struct Photo<'a> {
    pub small: &'a [u8],
    pub large: &'a [u8],
}

impl<'a> Photo<'a> {
    /// Reads an upload: the thumbnail, `small` bytes long, and right after it
    /// the photo.
    pub fn from_upload(upload: &'a [u8], small: usize) -> Result<Self, AppError> {
        let (small, large) = upload
            .split_at_checked(small)
            .ok_or_else(|| AppError::invalid("Fotka nedorazila celá. Zkuste to znovu."))?;
        if !small.starts_with(JPEG) || !large.starts_with(JPEG) {
            return Err(AppError::invalid("Fotka musí být ve formátu JPEG."));
        }
        if small.len() > MAX_SMALL || large.len() > MAX_LARGE {
            return Err(AppError::invalid("Fotka je příliš velká."));
        }
        Ok(Self { small, large })
    }

    /// Different for different photos, equal for equal ones.
    pub fn version(&self) -> String {
        let mut hash = Sha256::new();
        hash.update(self.small);
        hash.update(self.large);
        hex::encode(&hash.finalize()[..8])
    }
}
