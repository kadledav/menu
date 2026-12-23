//! Configuration from the environment.

use std::net::SocketAddr;
use std::path::PathBuf;

use jiff::tz::TimeZone;

/// Shorter passwords are refused at start.
const MIN_PASSWORD_CHARS: usize = 8;

// No `Debug`: the password must not end up in a log.
#[derive(Clone)]
pub struct Config {
    pub listen: SocketAddr,
    pub database: PathBuf,
    pub time_zone: TimeZone,
    /// The one password shared by the household.
    pub password: String,
    /// Host name the app is served under. When set, requests for any other
    /// host are refused, which stops DNS rebinding from a foreign page.
    pub public_host: Option<String>,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let var = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
        let listen = var("MENU_LISTEN").unwrap_or_else(|| "0.0.0.0:8080".to_owned());
        let zone = var("MENU_TIMEZONE").unwrap_or_else(|| "Europe/Prague".to_owned());
        let password = var("MENU_PASSWORD").ok_or("MENU_PASSWORD is not set")?;
        if password.chars().count() < MIN_PASSWORD_CHARS {
            return Err(format!(
                "MENU_PASSWORD needs at least {MIN_PASSWORD_CHARS} characters"
            ));
        }
        Ok(Self {
            password,
            listen: listen
                .parse()
                .map_err(|error| format!("MENU_LISTEN={listen}: {error}"))?,
            database: var("MENU_DB")
                .unwrap_or_else(|| "/data/menu.sqlite".to_owned())
                .into(),
            time_zone: TimeZone::get(&zone)
                .map_err(|error| format!("MENU_TIMEZONE={zone}: {error}"))?,
            public_host: var("MENU_PUBLIC_HOST").map(|host| host.to_lowercase()),
        })
    }
}
