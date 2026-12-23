//! One password for the whole household; a login is remembered per device.

use std::sync::Mutex;

use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::error::AppError;
use crate::store::Store;

/// A device stays logged in this long.
pub const SESSION_SECONDS: i64 = 180 * 24 * 3600;
/// Wrong passwords in a row that cost nothing.
const FREE_FAILURES: u32 = 5;
/// Longest pause between further attempts.
const MAX_PAUSE_SECONDS: i64 = 300;

pub struct Auth {
    password: String,
    failures: Mutex<Failures>,
}

#[derive(Default)]
struct Failures {
    count: u32,
    blocked_until: i64,
}

impl Auth {
    pub fn new(password: String) -> Self {
        Self {
            password,
            failures: Mutex::default(),
        }
    }

    /// Checks the password and returns the token for the device's cookie.
    pub fn login(&self, store: &Store, password: &str, now: i64) -> Result<String, AppError> {
        let mut failures = self
            .failures
            .lock()
            .map_err(|_| AppError::Internal("login state is poisoned".to_owned()))?;
        if now < failures.blocked_until {
            let wait = failures.blocked_until - now;
            return Err(AppError::invalid(format!(
                "Příliš mnoho pokusů. Zkus to znovu za {wait} s."
            )));
        }
        let matches = Sha256::digest(password).ct_eq(&Sha256::digest(&self.password));
        if !bool::from(matches) {
            failures.count = failures.count.saturating_add(1);
            if failures.count >= FREE_FAILURES {
                let doublings = (failures.count - FREE_FAILURES).min(10);
                failures.blocked_until = now + (5_i64 << doublings).min(MAX_PAUSE_SECONDS);
            }
            return Err(AppError::invalid("Heslo nesouhlasí."));
        }
        *failures = Failures::default();

        let mut random = [0; 32];
        getrandom::fill(&mut random).map_err(|error| AppError::Internal(error.to_string()))?;
        let token = hex::encode(random);
        store.add_session(&self.digest(&token), now, now + SESSION_SECONDS)?;
        Ok(token)
    }

    pub fn is_logged_in(&self, store: &Store, token: &str, now: i64) -> Result<bool, AppError> {
        store.has_session(&self.digest(token), now)
    }

    pub fn logout(&self, store: &Store, token: &str) -> Result<(), AppError> {
        store.remove_session(&self.digest(token))
    }

    /// What the database keeps instead of the token. The password is part of
    /// it, so changing the password logs every device out.
    fn digest(&self, token: &str) -> String {
        let mut hash = Sha256::new();
        hash.update(Sha256::digest(&self.password));
        hash.update(token);
        hex::encode(hash.finalize())
    }
}
