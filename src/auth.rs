//! One password for the whole household; a login is remembered per device.

mod attempts;
mod client;

use std::sync::Mutex;

use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use self::attempts::Attempts;
pub use self::client::Client;
use crate::error::AppError;
use crate::store::Store;

/// A device stays logged in this long.
pub const SESSION_SECONDS: i64 = 180 * 24 * 3600;

pub struct Auth {
    password: String,
    attempts: Mutex<Attempts>,
}

impl Auth {
    pub fn new(password: String) -> Self {
        Self {
            password,
            attempts: Mutex::default(),
        }
    }

    /// Checks the password and returns the token for the device's cookie.
    pub fn login(
        &self,
        store: &Store,
        client: Client,
        password: &str,
        now: i64,
    ) -> Result<String, AppError> {
        let mut attempts = self
            .attempts
            .lock()
            .map_err(|_| AppError::Internal("login state is poisoned".to_owned()))?;
        let wait = attempts.wait(client, now);
        if wait > 0 {
            return Err(AppError::invalid(format!(
                "Příliš mnoho pokusů. Zkuste to znovu za {wait} s."
            )));
        }
        let matches = Sha256::digest(password).ct_eq(&Sha256::digest(&self.password));
        if !bool::from(matches) {
            attempts.failed(client, now);
            tracing::warn!(%client, "a wrong password");
            return Err(AppError::invalid("Heslo nesouhlasí."));
        }
        attempts.succeeded(client);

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
    use axum::http::HeaderMap;

    use super::*;

    const PASSWORD: &str = "testovaci heslo";
    const START: i64 = 1_800_000_000;

    #[test]
    fn who_failed_too_often_waits_and_others_do_not() {
        let store = Store::in_memory().expect("in-memory database");
        let auth = Auth::new(PASSWORD.to_owned());
        let client = |last| Client::new(Some([192, 168, 1, last].into()), &HeaderMap::new(), false);
        let answer = |last, password, now| match auth.login(&store, client(last), password, now) {
            Ok(_) => "in".to_owned(),
            Err(error) => error.to_string(),
        };
        for _ in 0..5 {
            assert_eq!(answer(66, "spatne", START), "Heslo nesouhlasí.");
        }
        let wait = "Příliš mnoho pokusů. Zkuste to znovu za 5 s.";
        // Even the right password has to wait, and trying costs nothing.
        assert_eq!(answer(66, PASSWORD, START), wait);
        assert_eq!(answer(66, "spatne", START), wait);
        assert_eq!(answer(20, PASSWORD, START), "in");
        // That was no success of the guesser.
        assert_eq!(answer(66, PASSWORD, START), wait);
        assert_eq!(answer(66, PASSWORD, START + 5), "in");
        assert_eq!(answer(66, "spatne", START + 5), "Heslo nesouhlasí.");
        assert_eq!(answer(66, PASSWORD, START + 5), "in");
    }
}
