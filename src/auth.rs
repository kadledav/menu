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
/// Pause after the last free failure; it doubles with every further one.
const FIRST_PAUSE_SECONDS: i64 = 5;
/// The longest pause: guessing gets at most one attempt a minute, and the
/// household never waits longer because of somebody's typos.
const MAX_PAUSE_SECONDS: i64 = 60;
/// After this long without a wrong password the failures are forgotten.
const FORGET_SECONDS: i64 = 15 * 60;

pub struct Auth {
    password: String,
    failures: Mutex<Failures>,
}

/// Wrong passwords since the last right one.
#[derive(Default)]
struct Failures {
    count: u32,
    last: i64,
}

impl Failures {
    fn add(&mut self, now: i64) {
        if now - self.last >= FORGET_SECONDS {
            self.count = 0;
        }
        self.count = self.count.saturating_add(1);
        self.last = now;
    }

    /// Seconds until the next attempt is allowed; 0 when it is.
    fn wait(&self, now: i64) -> i64 {
        let Some(paid) = self.count.checked_sub(FREE_FAILURES) else {
            return 0;
        };
        let pause = (FIRST_PAUSE_SECONDS << paid.min(10)).min(MAX_PAUSE_SECONDS);
        let since = now - self.last;
        // A clock set back must not lock anybody out until it catches up.
        if (0..pause).contains(&since) {
            pause - since
        } else {
            0
        }
    }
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
        let wait = failures.wait(now);
        if wait > 0 {
            return Err(AppError::invalid(format!(
                "Příliš mnoho pokusů. Zkuste to znovu za {wait} s."
            )));
        }
        let matches = Sha256::digest(password).ct_eq(&Sha256::digest(&self.password));
        if !bool::from(matches) {
            failures.add(now);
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

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWORD: &str = "testovaci heslo";
    const START: i64 = 1_800_000_000;

    fn household() -> (Auth, Store) {
        let store = Store::in_memory().expect("in-memory database");
        (Auth::new(PASSWORD.to_owned()), store)
    }

    #[test]
    fn pauses_grow_to_a_minute_and_no_further() {
        let (auth, store) = household();
        let mut now = START;
        for _ in 0..FREE_FAILURES {
            assert!(auth.login(&store, "spatne", now).is_err());
        }
        for pause in [5, 10, 20, 40, 60, 60, 60] {
            // Even the right password has to wait, and trying costs nothing.
            assert!(auth.login(&store, PASSWORD, now + pause - 1).is_err());
            now += pause;
            assert!(auth.login(&store, "spatne", now).is_err());
        }
        assert!(auth.login(&store, PASSWORD, now + 60).is_ok());
        assert!(auth.login(&store, "spatne", now + 60).is_err());
        assert!(auth.login(&store, PASSWORD, now + 60).is_ok());
    }

    #[test]
    fn failures_are_forgotten_after_a_quiet_time() {
        let (auth, store) = household();
        for _ in 0..FREE_FAILURES {
            assert!(auth.login(&store, "spatne", START).is_err());
        }
        let later = START + FORGET_SECONDS;
        for _ in 1..FREE_FAILURES {
            assert!(auth.login(&store, "spatne", later).is_err());
        }
        assert!(auth.login(&store, PASSWORD, later).is_ok());
    }

    #[test]
    fn a_steady_guesser_gets_one_attempt_a_minute() {
        let (auth, store) = household();
        let tried = (0..24 * 3600)
            .filter(|second| {
                let answer = auth.login(&store, "spatne", START + second);
                matches!(answer, Err(AppError::Invalid(text)) if text == "Heslo nesouhlasí.")
            })
            .count();
        assert!(tried < 24 * 60 + 10, "{tried} attempts in a day");
    }
}
