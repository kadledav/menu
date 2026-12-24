//! Planning a week day by day, and what was refused on the way.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use jiff::civil::Date;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Answer, Shared, random};
use crate::error::AppError;
use crate::refusal::{self, During};
use crate::walk::{self, Agreed, Question, Review, Reviewed, Setup, Start};

#[derive(Deserialize)]
pub struct Asked {
    /// A day of the week the page showed, this one when not given.
    week: Option<Date>,
}

pub async fn setup(State(app): Shared, Query(asked): Query<Asked>) -> Answer<Setup> {
    let today = app.today();
    Ok(Json(walk::setup(&*app.store()?, asked.week, today)?))
}

pub async fn start(State(app): Shared, Json(start): Json<Start>) -> Result<StatusCode, AppError> {
    let today = app.today();
    app.store()?
        .atomically(|store| walk::start(store, &start, today))?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn offer(State(app): Shared, Json(question): Json<Question>) -> Answer<walk::Answer> {
    let today = app.today();
    Ok(Json(walk::offer(&*app.store()?, &question, today, random)?))
}

pub async fn review(State(app): Shared, Json(review): Json<Review>) -> Answer<Vec<Reviewed>> {
    let today = app.today();
    Ok(Json(walk::review(&*app.store()?, &review, today)?))
}

pub async fn save(State(app): Shared, Json(agreed): Json<Agreed>) -> Answer<Value> {
    let today = app.today();
    let doubles = app
        .store()?
        .atomically(|store| walk::save(store, &agreed, today))?;
    Ok(Json(json!({ "doubles": doubles })))
}

#[derive(Deserialize)]
pub struct Refused {
    during: During,
}

/// Sent again it changes nothing. Answers the day it is written under, for
/// taking it back.
pub async fn refuse(
    State(app): Shared,
    Path(meal_id): Path<i64>,
    Json(refused): Json<Refused>,
) -> Answer<Value> {
    let today = app.today();
    app.store()?
        .atomically(|store| refusal::refuse(store, meal_id, refused.during, today))?;
    Ok(Json(json!({ "date": today })))
}

#[derive(Deserialize)]
pub struct TakenBack {
    date: Date,
}

pub async fn take_back(
    State(app): Shared,
    Path(meal_id): Path<i64>,
    Query(taken_back): Query<TakenBack>,
) -> Result<StatusCode, AppError> {
    app.store()?.remove_refusal(meal_id, taken_back.date)?;
    Ok(StatusCode::NO_CONTENT)
}
