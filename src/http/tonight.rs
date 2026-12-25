//! The first screen and how a dinner was.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use jiff::civil::Date;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Answer, Shared, random};
use crate::changing::Done;
use crate::error::AppError;
use crate::hurry::{self, Found, Hurry};
use crate::moving::Shown;
use crate::planner::SuggestRequest;
use crate::store::{Taste, Who};
use crate::swapping::{self, Swap};
use crate::taste;
use crate::three::{self, Open, Opened, SharedThree};
use crate::today::{self, Today};
use crate::twice::{Rest, eat_rest};
use crate::uncooked::{self, Evening};

pub async fn today(State(app): Shared) -> Answer<Today> {
    let today = app.today();
    Ok(Json(today::view(&*app.store()?, today)?))
}

/// What could be had instead of the dinner of today, or when there is none.
pub async fn swaps(State(app): Shared) -> Answer<Vec<Swap>> {
    let today = app.today();
    Ok(Json(swapping::swaps(&*app.store()?, today)?))
}

/// The dinners that both phones offer for tonight, if there are any.
pub async fn shared_three(State(app): Shared) -> Answer<Option<SharedThree>> {
    let today = app.today();
    Ok(Json(three::shared(&*app.store()?, today)?))
}

/// Other ones for both, or those that the other phone has brought meanwhile.
pub async fn open_three(State(app): Shared, Json(ask): Json<Open>) -> Answer<Opened> {
    let today = app.today();
    let opened = app
        .store()?
        .atomically(|store| three::open(store, &ask, today, random))?;
    Ok(Json(opened))
}

#[derive(Deserialize)]
pub struct ThoseThree {
    number: i64,
}

pub async fn sent_three(
    State(app): Shared,
    Json(those): Json<ThoseThree>,
) -> Result<StatusCode, AppError> {
    let today = app.today();
    app.store()?
        .atomically(|store| three::mark_sent(store, those.number, today))?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn close_three(
    State(app): Shared,
    Json(those): Json<ThoseThree>,
) -> Result<StatusCode, AppError> {
    let today = app.today();
    app.store()?
        .atomically(|store| three::close(store, those.number, today))?;
    Ok(StatusCode::NO_CONTENT)
}

/// For one phone only. A page from before version 0.9 asks for it.
pub async fn three(State(app): Shared, Json(request): Json<SuggestRequest>) -> Answer<Value> {
    let today = app.today();
    let offers = three::offers(&*app.store()?, &request, today, random)?;
    Ok(Json(json!({ "offers": offers })))
}

#[derive(Deserialize)]
pub struct ShownBefore {
    meals: Vec<i64>,
    who: Who,
}

/// Also only for a page from before version 0.9.
pub async fn three_shown(State(app): Shared, Json(before): Json<ShownBefore>) -> Answer<Value> {
    let today = app.today();
    let offers = three::shown(&*app.store()?, &before.meals, before.who, today)?;
    Ok(Json(json!({ "offers": offers })))
}

#[derive(Deserialize)]
pub struct Unwanted {
    meals: Vec<i64>,
}

/// Answers the day it is written under, for taking it back.
pub async fn none_of_three(State(app): Shared, Json(none): Json<Unwanted>) -> Answer<Value> {
    let today = app.today();
    app.store()?
        .atomically(|store| three::none_of(store, &none.meals, today))?;
    Ok(Json(json!({ "date": today })))
}

#[derive(Deserialize)]
pub struct TakenBack {
    meals: Vec<i64>,
    date: Date,
}

pub async fn three_again(
    State(app): Shared,
    Json(taken_back): Json<TakenBack>,
) -> Result<StatusCode, AppError> {
    let TakenBack { meals, date } = taken_back;
    app.store()?
        .atomically(|store| three::again(store, &meals, date))?;
    Ok(StatusCode::NO_CONTENT)
}

/// What was left of a dinner instead of whatever is planned for today.
pub async fn rest(State(app): Shared, Json(wish): Json<Rest>) -> Answer<Done> {
    let ((), done) = app.change_plan(|store, today| eat_rest(store, &wish, today))?;
    Ok(Json(done))
}

/// Something quick instead of the planned dinner. When nothing is ready for that, nothing
/// changes and the answer is what comes nearest.
pub async fn hurry(State(app): Shared, Json(wish): Json<Hurry>) -> Answer<Value> {
    let instead = match wish.instead {
        Some(instead) => instead,
        None => {
            let today = app.today();
            let look = |store: &_| hurry::find_quick(store, &wish, today, random);
            let found = app.store()?.as_if(look)?;
            match found {
                Found::Ready(instead) => instead,
                Found::Nearest(nearest) => {
                    return Ok(Json(json!({ "done": null, "nearest": nearest })));
                }
            }
        }
    };
    let (done, _) =
        app.change_plan(|store, today| hurry::have_instead(store, &wish, instead, today))?;
    Ok(Json(json!({ "done": done })))
}

pub async fn plan_back(
    State(app): Shared,
    Json(shown): Json<Shown>,
) -> Result<StatusCode, AppError> {
    app.change_plan(|store, today| hurry::take_back(store, shown, today))?;
    Ok(StatusCode::NO_CONTENT)
}

/// The dinner of a past day, for whoever says that it was not cooked. Null when there was
/// none.
pub async fn evening(State(app): Shared, Path(date): Path<Date>) -> Answer<Option<Evening>> {
    let today = app.today();
    let store = app.store()?;
    Ok(Json(uncooked::evening(
        &store,
        &store.plan()?,
        date,
        today,
    )?))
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
