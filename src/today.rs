//! The first screen: the dinner of today and at most one question.

use jiff::ToSpan;
use jiff::civil::Date;
use serde::Serialize;

use crate::dates::{is_workday, monday_of};
use crate::error::AppError;
use crate::freezer::{self, Freezer};
use crate::hurry::{self, Waiting};
use crate::planner::{self, DayView};
use crate::store::{LeftFood, Store, Who};
use crate::uncooked::{self, Evening};
use crate::{leftover, shopping, taste, three};

#[derive(Debug, Serialize)]
pub struct Today {
    pub day: DayView,
    /// The planned dinner that this one stands in for since somebody was in a hurry.
    pub waiting: Option<Waiting>,
    /// Who eats when somebody decides to cook after all.
    pub eaters: Who,
    pub question: Option<Question>,
    /// The dinner of yesterday, when it could be had tonight: it was not cooked, or some of
    /// it is left.
    pub yesterday: Option<Evening>,
    /// Dinners that either phone offers for tonight.
    pub three: Option<three::Mark>,
    /// What somebody has to take out of the freezer for tomorrow.
    pub freezer: Option<Freezer>,
    /// How much time they said there is for cooking on working days, when it is one.
    pub max_minutes: Option<u32>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Question {
    /// What became of these foods? One question after another, each about some of them.
    /// The answers bring `stamp` back.
    Left {
        foods: Vec<Vec<LeftName>>,
        stamp: i64,
    },
    /// How was the dinner of yesterday, or was it not cooked at all?
    Taste(Evening),
}

#[derive(Debug, Serialize)]
pub struct LeftName {
    pub key: String,
    pub name: String,
}

pub fn view(store: &Store, today: Date) -> Result<Today, AppError> {
    let plan = store.plan()?;
    let yesterday = uncooked::evening(store, &plan, today.saturating_sub(1.day()), today)?;
    Ok(Today {
        yesterday: yesterday.filter(|evening| evening.tonight.is_some()),
        day: planner::view(store, &plan, today)?,
        waiting: hurry::waiting(store, today)?,
        eaters: planner::eaters(store, &plan, today)?,
        max_minutes: match is_workday(today) {
            true => store.workday_minutes()?,
            false => None,
        },
        three: three::mark(store, today)?,
        freezer: freezer::to_take_out(store, &plan, today)?,
        // Food does not wait, so it goes first.
        question: match left(store, today)? {
            Some(question) => Some(question),
            None => taste::to_ask(store, &plan, today)?.map(Question::Taste),
        },
    })
}

/// Names of what the shopping list still has for the dinner of today. Of salt and the
/// like only what somebody was asked about: most likely the rest is there.
pub fn missing(store: &Store, today: Date) -> Result<Vec<String>, AppError> {
    let list = shopping::list(store, monday_of(today), today)?;
    let is_for_today = |item: &shopping::Item| {
        let tonight = item.tonight.as_ref();
        tonight.is_some_and(|tonight| !tonight.days.is_empty())
    };
    let items = list.items.into_iter().filter(is_for_today);
    let missing = items.filter(|item| !item.is_unasked);
    Ok(missing.map(|item| item.name).collect())
}

fn left(store: &Store, today: Date) -> Result<Option<Question>, AppError> {
    let name = |food: LeftFood| LeftName {
        key: food.key,
        name: food.name,
    };
    let foods: Vec<Vec<LeftName>> = leftover::to_ask(store, today)?
        .into_iter()
        .map(|foods| foods.into_iter().map(name).collect())
        .collect();
    let stamp = store.last_change()?;
    Ok((!foods.is_empty()).then_some(Question::Left { foods, stamp }))
}
