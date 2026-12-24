//! The first screen and how a dinner was.

use axum::Json;
use axum::extract::{Path, State};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Answer, Shared};
use crate::store::Taste;
use crate::swapping::{self, Swap};
use crate::taste;
use crate::today::{self, Today};

pub async fn today(State(app): Shared) -> Answer<Today> {
    let today = app.today();
    Ok(Json(today::view(&*app.store()?, today)?))
}

/// What could be had instead of the dinner of today, or when there is none.
pub async fn swaps(State(app): Shared) -> Answer<Vec<Swap>> {
    let today = app.today();
    Ok(Json(swapping::swaps(&*app.store()?, today)?))
}

#[derive(Deserialize)]
pub struct Said {
    /// None takes back the only answer there was.
    taste: Option<Taste>,
}

/// The last word holds, whoever says it. Answers the one before, to be sent again
/// when this one is taken back.
pub async fn say(State(app): Shared, Path(id): Path<i64>, Json(said): Json<Said>) -> Answer<Value> {
    let before = app
        .store()?
        .atomically(|store| taste::say(store, id, said.taste))?;
    Ok(Json(json!({ "before": before })))
}
