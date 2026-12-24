//! The shopping list, and what phones change in it.

use std::collections::HashSet;

use axum::Json;
use axum::extract::{Path, State};
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Answer, Shared};
use crate::changes::{self, Refused};
use crate::dates::monday_of;
use crate::department::{DEPARTMENTS, Department, Titled};
use crate::error::AppError;
use crate::store::Store;
use crate::{own, shopping};

/// More than a phone sends at once.
const MAX_CHANGES: usize = 200;
/// Names offered while typing.
const OFFERED: u32 = 80;

/// All the page needs, so that it works also without a server later.
#[derive(Serialize)]
pub struct Page {
    today: Date,
    /// Monday of this week.
    current: Date,
    /// Monday of the week the list is for.
    monday: Date,
    /// Monday of the list that somebody opened from the plan today.
    opened: Option<Date>,
    /// The number of the last change that is in it.
    stamp: i64,
    departments: &'static [Titled],
    /// What was added by hand before.
    offered: Vec<Offered>,
    #[serde(flatten)]
    list: shopping::List,
}

#[derive(Serialize)]
struct Offered {
    name: String,
    department: Department,
}

fn page(store: &Store, monday: Date, today: Date) -> Result<Page, AppError> {
    let placements = store.placements()?;
    let offered = |(key, name): (String, String)| Offered {
        department: Department::placed(&placements, &key, &name),
        name,
    };
    Ok(Page {
        today,
        current: monday_of(today),
        monday,
        opened: store.opened_list(today)?,
        stamp: store.last_change()?,
        departments: DEPARTMENTS,
        offered: store.own_names(OFFERED)?.into_iter().map(offered).collect(),
        list: shopping::list(store, monday, today)?,
    })
}

/// For the week that shopping is most likely for.
pub async fn nearest(State(app): Shared) -> Answer<Page> {
    let today = app.today();
    let store = app.store()?;
    let monday = shopping::nearest_week(&store, today)?;
    Ok(Json(page(&store, monday, today)?))
}

pub async fn week(State(app): Shared, Path(monday): Path<Date>) -> Answer<Page> {
    let today = app.today();
    Ok(Json(page(&*app.store()?, monday_of(monday), today)?))
}

#[derive(Deserialize)]
pub struct Changes {
    /// The week to answer with, the nearest one when not given.
    week: Option<Date>,
    /// Oldest first. Read one by one: one that is broken does not hold up the
    /// others for ever.
    changes: Vec<Value>,
}

#[derive(Serialize)]
pub struct Changed {
    refused: Vec<Refused>,
    #[serde(flatten)]
    page: Page,
}

pub async fn change(State(app): Shared, Json(sent): Json<Changes>) -> Answer<Changed> {
    if sent.changes.len() > MAX_CHANGES {
        return Err(AppError::invalid("Příliš mnoho změn najednou."));
    }
    let today = app.today();
    let store = app.store()?;
    let refused = changes::make(&store, sent.changes, today)?;
    let monday = match sent.week {
        Some(week) => monday_of(week),
        None => shopping::nearest_week(&store, today)?,
    };
    Ok(Json(Changed {
        refused,
        page: page(&store, monday, today)?,
    }))
}

/// The ticked lines as the page showed them.
#[derive(Deserialize)]
pub struct Basket {
    /// Of what was bought for dinners.
    keys: HashSet<String>,
    /// Ids of what was added by hand.
    #[serde(default)]
    own: HashSet<String>,
}

/// The end of the shopping: food for dinners is at home now, what was added by
/// hand leaves the list.
pub async fn put_away(
    State(app): Shared,
    Path(monday): Path<Date>,
    Json(basket): Json<Basket>,
) -> Answer<Page> {
    let today = app.today();
    let monday = monday_of(monday);
    let page = app.store()?.atomically(|store| {
        shopping::stock_bought(store, monday, today, &basket.keys)?;
        own::put_away(store, &basket.own, today)?;
        page(store, monday, today)
    })?;
    Ok(Json(page))
}
